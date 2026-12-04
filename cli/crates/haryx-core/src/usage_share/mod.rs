//! Usage share between a user's machines (`docs/usage-share-plan.md`).
//!
//! The usage endpoint's budget belongs to the Claude account, not to the machine. Every machine
//! of a HaryX user that collects usage for the same account therefore shares one encrypted sync
//! row per account (kind `usage`), read and written directly by the collector, outside the sync
//! pass:
//!
//! 1. [`UsageShare::pull`]: list the rows and merge them into the local store — a newer reading
//!    and its plan, a later backoff, another machine's live lease, the other machines' ledger
//!    entries and active marks. The local store then decides eligibility as usual.
//! 2. [`Pass::claim`]: compare-and-set this machine's lease (and its ledger entry) into each row
//!    it is about to fetch; a lost race gives the local lease back.
//! 3. [`Pass::push`]: write each recorded outcome back, so the other machines adopt it.
//!
//! Any failure (signed out, sync locked, offline, a server without the kind) leaves collection as
//! it was without the share; the collector then widens its own cadence by the other machines its
//! ledger saw ([`Pass`] absent or [`Pass::degraded`]).
//!
//! The rows live in a **scope**: the user's own `/sync/rows`, sealed with the sync key, or a
//! team's `/teams/{team}/rows`, sealed with the team key, for accounts shared in that team
//! (`docs/team-share-plan.md`). Same row format, same merge, one implementation: a [`Pass`] is
//! one [`Scoped`] pass per scope, each over the accounts that scope coordinates.

mod row;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use log::debug;

pub use row::Clock;

use crate::account::{Backend, SessionStore};
use crate::poll_policy::ACTIVE_MARK_TTL_S;
use crate::sync::crypto::SyncKey;
use crate::sync::remote::{Api, Remote, Row};
use crate::sync::sources::label;
use crate::sync::{self, Document, KIND_USAGE, Opened, SyncError};
use crate::usage_store::{CLAIM_TTL_S, Identities, Identity, SharedState, UsageStore};

/// A connection to one scope's rows, with the key they are sealed with.
pub struct Connection {
    pub remote: Box<dyn Remote + Send + Sync>,
    pub key: SyncKey,
    /// `None`: the user's own rows; `Some(team id)`: that team's rows.
    pub team: Option<String>,
}

/// The scopes to coordinate in. `teams` maps each slot coordinated in a team to the team's id
/// (shared slots, and own slots of an account shared in a team); the connections it answers are
/// the user's own (when sharing between machines is on) and those teams'.
type Connect =
    Box<dyn Fn(&BTreeMap<String, String>) -> Result<Vec<Connection>, SyncError> + Send + Sync>;

/// This machine's handle on the shared usage rows.
pub struct UsageShare {
    machine: String,
    /// This machine's name, shared with a reading it took so the others can say where it came
    /// from.
    name: String,
    connect: Connect,
}

impl std::fmt::Debug for UsageShare {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UsageShare")
            .field("machine", &self.machine)
            .finish_non_exhaustive()
    }
}

/// Unix seconds now.
fn unix_now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// The signed-in session's connections, renewing the access token when needed: the user's own
/// rows, and the rows of every team in `teams` whose key this machine holds (`haryx sync` keeps
/// them, [`crate::team::keys`]). Opening one makes no request.
fn connect_store(
    store_root: &Path,
    teams: &BTreeMap<String, String>,
) -> Result<Vec<Connection>, SyncError> {
    let sessions = SessionStore::for_store(store_root);
    let backend = Backend::from_env();
    let session = sessions
        .current(&backend, unix_now())?
        .ok_or(SyncError::NotSignedIn)?;
    let key = sync::unlocked_key(sessions.vault(), &session.user.id, backend.issuer())?
        .ok_or(SyncError::Locked)?;
    let api = || Api::new(&backend, &sessions, &session.access_token);
    let mut out = vec![Connection {
        remote: Box::new(api()),
        key,
        team: None,
    }];
    let wanted: BTreeSet<&String> = teams.values().collect();
    let mut held = crate::team::keys::load(sessions.vault(), &session.user.id, backend.issuer());
    for team in wanted {
        let Some(team_key) = held.remove(team) else {
            debug!("usage share: no key for team {team} yet");
            continue;
        };
        out.push(Connection {
            remote: Box::new(crate::team::TeamRows::new(api(), team)),
            key: team_key,
            team: Some(team.clone()),
        });
    }
    Ok(out)
}

impl UsageShare {
    pub fn new(machine: impl Into<String>, connect: Connect) -> Self {
        UsageShare {
            machine: machine.into(),
            name: crate::machine::default_name(),
            connect,
        }
    }

    /// The share of the haryx store at `store_root`, as the HaryX user signed in there.
    pub fn for_store(store_root: &Path) -> Self {
        let root = store_root.to_path_buf();
        UsageShare::new(
            crate::machine::machine_id(store_root),
            Box::new(move |teams| connect_store(&root, teams)),
        )
    }

    pub fn machine(&self) -> &str {
        &self.machine
    }

    /// Read the shared rows of `identities` and merge them into `store`. `teams` maps the slots
    /// coordinated in a team to its id; the others are the user's own. `None` when the share is
    /// unavailable this time (not signed in, locked, offline, refused); the reason is logged.
    pub fn pull(
        &self,
        store: &UsageStore,
        identities: &Identities,
        teams: &BTreeMap<String, String>,
    ) -> Option<Pass<'_>> {
        let conns = (self.connect)(teams)
            .map_err(|err| debug!("usage share unavailable: {err}"))
            .ok()?;
        let mut scopes = Vec::new();
        let mut degraded = false;
        let mut covered = BTreeSet::new();
        for conn in conns {
            let mine: Identities = identities
                .iter()
                .filter(|(num, _)| teams.get(*num) == conn.team.as_ref())
                .map(|(n, i)| (n.clone(), i.clone()))
                .collect();
            if mine.is_empty() {
                continue;
            }
            match self.pull_scope(store, conn, &mine) {
                Some(scoped) => {
                    covered.extend(mine.keys().cloned());
                    scopes.push((scoped, mine));
                }
                None => degraded = true,
            }
        }
        // A team account whose team key this machine lacks is not coordinated this pass.
        degraded |= teams
            .keys()
            .any(|num| identities.contains_key(num) && !covered.contains(num));
        if scopes.is_empty() {
            return None;
        }
        Some(Pass { scopes, degraded })
    }

    fn pull_scope(
        &self,
        store: &UsageStore,
        conn: Connection,
        identities: &Identities,
    ) -> Option<Scoped<'_>> {
        let listing = conn
            .remote
            .list_kind(KIND_USAGE)
            .map_err(|err| debug!("usage share: listing failed: {err}"))
            .ok()?;
        let clock = Clock::new(store.now(), listing.server_now);
        let keys: BTreeMap<String, String> = identities
            .iter()
            .map(|(num, identity)| (num.clone(), row_key(&conn.key, identity)))
            .collect();
        let mut slots = BTreeMap::new();
        for row in &listing.rows {
            let Some(num) = keys.iter().find(|(_, k)| **k == row.key).map(|(n, _)| n) else {
                continue;
            };
            slots.insert(num.clone(), Slot::of(&conn.key, row, clock));
        }
        let peers: BTreeMap<String, SharedState> = slots
            .iter()
            .filter_map(|(num, slot)| Some((num.clone(), slot.state.clone()?)))
            .collect();
        if let Err(err) = store.merge_peers(&peers, identities, &self.machine) {
            debug!("usage share: merging failed: {err}");
            return None;
        }
        Some(Scoped {
            share: self,
            conn,
            clock,
            keys,
            slots,
            degraded: false,
        })
    }
}

fn row_key(key: &SyncKey, identity: &Identity) -> String {
    key.row_key(&label("usage", &identity.0, &identity.1))
}

/// What the server holds for one account.
#[derive(Debug, Clone)]
struct Slot {
    version: i64,
    /// `None`: the row did not open with this key (replaced on the next write).
    state: Option<SharedState>,
    /// Written by a newer HaryX in a shape this one does not read: never overwritten.
    unreadable: bool,
}

impl Slot {
    fn of(key: &SyncKey, row: &Row, clock: Clock) -> Self {
        match sync::open(key, row) {
            Opened::Doc(doc) => Slot {
                version: row.version,
                state: Some(row::read(&doc.values, clock)),
                unreadable: false,
            },
            Opened::Foreign => Slot {
                version: row.version,
                state: None,
                unreadable: false,
            },
            Opened::Unreadable => Slot {
                version: row.version,
                state: None,
                unreadable: true,
            },
        }
    }
}

/// How one write went.
enum Wrote {
    Done,
    /// Another machine wrote first.
    Lost,
    /// The server could not be reached or refused: stop coordinating this pass.
    Failed,
}

/// One collection pass's view of the shared rows, one [`Scoped`] pass per scope.
pub struct Pass<'a> {
    scopes: Vec<(Scoped<'a>, Identities)>,
    /// A scope with accounts to coordinate was unavailable.
    degraded: bool,
}

impl Pass<'_> {
    /// The clock of the user's own scope (or the first one): the measured server skew.
    #[cfg(test)]
    pub(crate) fn clock(&self) -> Clock {
        self.scopes
            .first()
            .map(|(s, _)| s.clock)
            .unwrap_or_default()
    }

    /// Whether a scope was unavailable or a write failed this pass, so the machines are not
    /// coordinated right now.
    pub fn degraded(&self) -> bool {
        self.degraded || self.scopes.iter().any(|(s, _)| s.degraded)
    }

    /// The slots some scope coordinates this pass.
    pub fn coordinates(&self) -> BTreeSet<String> {
        self.scopes
            .iter()
            .flat_map(|(_, mine)| mine.keys().cloned())
            .collect()
    }

    /// [`Scoped::claim`] in every scope, over the accounts it coordinates.
    pub fn claim(
        &mut self,
        store: &UsageStore,
        claims: &BTreeMap<String, String>,
        _identities: &Identities,
        active: &BTreeSet<String>,
    ) -> BTreeMap<String, String> {
        let mut lost = BTreeMap::new();
        for (scoped, mine) in &mut self.scopes {
            lost.extend(scoped.claim(store, claims, mine, active));
        }
        lost
    }

    /// [`Scoped::push`] in every scope, over the accounts it coordinates.
    pub fn push(
        &mut self,
        store: &UsageStore,
        nums: &BTreeSet<String>,
        _identities: &Identities,
        active: &BTreeSet<String>,
    ) {
        for (scoped, mine) in &mut self.scopes {
            scoped.push(store, nums, mine, active);
        }
    }
}

/// One scope's part of a [`Pass`].
struct Scoped<'a> {
    share: &'a UsageShare,
    conn: Connection,
    clock: Clock,
    keys: BTreeMap<String, String>,
    slots: BTreeMap<String, Slot>,
    degraded: bool,
}

impl Scoped<'_> {
    fn me(&self) -> &str {
        &self.share.machine
    }

    /// This machine's name in the user's own scope; none in a team's.
    fn name(&self) -> Option<&str> {
        self.conn.team.is_none().then_some(self.share.name.as_str())
    }

    /// Compare-and-set `state` as the row of `num`.
    fn write(&mut self, num: &str, identity: &Identity, state: &SharedState, now: f64) -> Wrote {
        let Some(row_key) = self.keys.get(num).cloned() else {
            return Wrote::Failed;
        };
        let current = self.slots.get(num).map(|s| s.version);
        let doc = Document {
            kind: KIND_USAGE.to_owned(),
            key: row_key.clone(),
            version: current.map_or(1, |v| v + 1),
            values: row::write(identity, state, self.me(), self.name(), self.clock, now),
            changed_at: self.clock.to_server(now) as i64,
        };
        let sealed = serde_json::to_vec(&doc)
            .map_err(|e| SyncError::Local(e.to_string()))
            .and_then(|plain| self.conn.key.seal(&plain));
        let body = match sealed {
            Ok(body) => body,
            Err(err) => {
                debug!("usage share: sealing failed: {err}");
                return Wrote::Failed;
            }
        };
        let result = match current {
            Some(version) => self
                .conn
                .remote
                .update(KIND_USAGE, &row_key, &body, version),
            None => self.conn.remote.insert(KIND_USAGE, &row_key, &body),
        };
        match result {
            Ok(Some(row)) => {
                self.slots.insert(
                    num.to_owned(),
                    Slot {
                        version: row.version,
                        state: Some(state.clone()),
                        unreadable: false,
                    },
                );
                Wrote::Done
            }
            Ok(None) => Wrote::Lost,
            Err(err) => {
                debug!("usage share: writing failed: {err}");
                self.degraded = true;
                Wrote::Failed
            }
        }
    }

    /// The active marks to write: the other machines' live ones, and this machine's when the
    /// account is active here.
    fn marks(&self, num: &str, is_active: bool, now: f64) -> BTreeMap<String, f64> {
        let mut marks: BTreeMap<String, f64> = self
            .slots
            .get(num)
            .and_then(|s| s.state.as_ref())
            .map(|s| s.active_on.clone())
            .unwrap_or_default();
        marks.retain(|by, until| by != self.me() && *until > now);
        if is_active {
            marks.insert(self.me().to_owned(), now + ACTIVE_MARK_TTL_S);
        }
        marks
    }

    /// Take the shared lease of every account this machine reserved. Returns the reservations
    /// lost to another machine (the caller releases them and does not fetch). A failed write keeps
    /// the remaining reservations: without the server, collection goes on as before the share.
    fn claim(
        &mut self,
        store: &UsageStore,
        claims: &BTreeMap<String, String>,
        identities: &Identities,
        active: &BTreeSet<String>,
    ) -> BTreeMap<String, String> {
        let now = store.now();
        let local = store.shared_states(identities);
        let mut lost = BTreeMap::new();
        for (num, claim_id) in claims {
            if self.degraded {
                break;
            }
            let Some(identity) = identities.get(num) else {
                continue;
            };
            let slot = self.slots.get(num);
            if slot.is_some_and(|s| s.unreadable) {
                continue;
            }
            let remote = slot.and_then(|s| s.state.clone());
            let taken = remote.as_ref().is_some_and(|r| {
                r.claim_until.is_some_and(|until| until > now)
                    && r.claim_by.as_deref() != Some(self.me())
            });
            if taken {
                lost.insert(num.clone(), claim_id.clone());
                continue;
            }
            let mut state = remote
                .or_else(|| local.get(num).cloned())
                .unwrap_or_default();
            state.claim_until = Some(now + CLAIM_TTL_S);
            state.claim_by = Some(self.me().to_owned());
            state.requests.retain(|(_, by)| by != self.me());
            state.requests.extend(
                local
                    .get(num)
                    .map(|l| l.requests.clone())
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(_, by)| by == crate::usage_store::LOCAL_MACHINE),
            );
            state.active_on = self.marks(num, active.contains(num), now);
            if let Wrote::Lost = self.write(num, identity, &state, now) {
                lost.insert(num.clone(), claim_id.clone());
            }
        }
        lost
    }

    /// Share the outcomes this machine recorded for `nums`, clearing its leases, and renew its
    /// active mark on the other active accounts. A row another machine changed since this pass
    /// read it is read again, merged, and written once more.
    fn push(
        &mut self,
        store: &UsageStore,
        nums: &BTreeSet<String>,
        identities: &Identities,
        active: &BTreeSet<String>,
    ) {
        let now = store.now();
        let mut local = store.shared_states(identities);
        for num in nums {
            if self.degraded {
                return;
            }
            let Some(identity) = identities.get(num) else {
                continue;
            };
            if self.slots.get(num).is_some_and(|s| s.unreadable) {
                continue;
            }
            for attempt in 0..2 {
                let Some(mut state) = local.get(num).cloned() else {
                    break;
                };
                state.claim_until = None;
                state.claim_by = None;
                state.active_on = self.marks(num, active.contains(num), now);
                match self.write(num, identity, &state, now) {
                    Wrote::Done | Wrote::Failed => break,
                    Wrote::Lost if attempt == 0 => {
                        if !self.reread(store, num, identities) {
                            break;
                        }
                        local = store.shared_states(identities);
                    }
                    Wrote::Lost => debug!("usage share: row {num} kept changing; not shared"),
                }
            }
        }
        self.mark_active(store, nums, identities, active, now);
    }

    /// Renew this machine's active mark where it is about to lapse (accounts not just pushed).
    fn mark_active(
        &mut self,
        store: &UsageStore,
        done: &BTreeSet<String>,
        identities: &Identities,
        active: &BTreeSet<String>,
        now: f64,
    ) {
        for num in active.difference(done) {
            if self.degraded {
                return;
            }
            let Some(identity) = identities.get(num) else {
                continue;
            };
            let Some(slot) = self.slots.get(num).cloned() else {
                continue;
            };
            let Some(mut state) = slot.state.filter(|_| !slot.unreadable) else {
                continue;
            };
            let fresh = state
                .active_on
                .get(self.me())
                .is_some_and(|until| *until > now + ACTIVE_MARK_TTL_S / 2.0);
            if fresh {
                continue;
            }
            state.active_on = self.marks(num, true, now);
            let _ = self.write(num, identity, &state, now);
        }
        let _ = store;
    }

    /// Read one row again after a lost write and merge it; false when that failed.
    fn reread(&mut self, store: &UsageStore, num: &str, identities: &Identities) -> bool {
        let Some(row_key) = self.keys.get(num).cloned() else {
            return false;
        };
        let listing = match self.conn.remote.list_kind(KIND_USAGE) {
            Ok(listing) => listing,
            Err(err) => {
                debug!("usage share: re-reading failed: {err}");
                self.degraded = true;
                return false;
            }
        };
        let Some(row) = listing.rows.iter().find(|r| r.key == row_key) else {
            self.slots.remove(num);
            return true;
        };
        let slot = Slot::of(&self.conn.key, row, self.clock);
        if let Some(state) = &slot.state {
            let one = BTreeMap::from([(num.to_owned(), state.clone())]);
            if let Err(err) = store.merge_peers(&one, identities, self.me()) {
                debug!("usage share: merging failed: {err}");
                return false;
            }
        }
        self.slots.insert(num.to_owned(), slot);
        true
    }
}
