//! Codex CLI slots as `provider-credential` rows (`docs/codex-plan.md`, Sync).
//!
//! One row per Codex account, matched across machines by an HMAC of its identity (ChatGPT account
//! and user ids, or the API key's fingerprint). The body is end-to-end encrypted like every row;
//! the sign-in itself (`token`: the whole `auth.json`, ChatGPT tokens or API key) is merged as a
//! digest. `provider: "codex"` is inside the body, so the server cannot tell the tools apart, and
//! older HaryX versions skip the row.
//!
//! Two things are not left to the three-way merge's "later change wins":
//!
//! - **The sign-in** (`token`, `rev`, `lastRefresh`, `signedIn`, `email`, `plan`) moves as one: the
//!   copy with the newer tokens wins (`lastRefresh`, else the access token's `iat`, else its `exp`),
//!   then the higher `rev`. A machine changing the sign-in (new tokens, or signed in or out) bumps
//!   `rev`, so a sign-out with the same tokens still spreads; saving the same sign-in again does
//!   not. A synced copy never replaces a sealed one with strictly newer tokens.
//! - **The refresh lease** (`leaseBy`, `leaseUntil`, ChatGPT slots only): a live lease another
//!   machine holds is kept; a lapsed one is claimed. Both machines writing at once is settled by
//!   the server's compare-and-swap on the row version: the loser starts the pass over and then
//!   sees the winner's lease. The lease is copied to [`lease`] so only its holder refreshes.
//!
//! A newer sign-in for the slot that is active here also goes into the live Codex, through
//! [`switch::sync_live`], only while the live sign-in is still that account's and older, and no
//! `codex` runs; otherwise a later sync does it.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::Value;

use super::crypto::SyncKey;
use super::merge::Values;
use super::state::State;
use super::{Context, Item, KIND_PROVIDER_CREDENTIAL, RemoteDoc, Skipped, SyncError};
use crate::credentials::{KeychainBackend, Tunables};
use crate::provider::codex::lease::{self, LEASE_TTL_S, Lease, RENEW_BELOW_S};
use crate::provider::codex::{Account, AuthJson, CodexStore, Kind, Synced, switch};

const PROVIDER: &str = "codex";
/// The fields of one sign-in, which travel together (the newest `rev` wins).
const SIGN_IN: [&str; 6] = ["token", "rev", "lastRefresh", "signedIn", "email", "plan"];
pub(super) const LEASE_BY: &str = "leaseBy";
pub(super) const LEASE_UNTIL: &str = "leaseUntil";

/// The Codex store beside the Claude accounts this sync works on.
pub(super) fn codex_store(ctx: &Context<'_>) -> CodexStore {
    let env = ctx.switcher.path_env();
    let keychain: Arc<dyn KeychainBackend> = ctx.switcher.keychain.clone();
    #[cfg(not(test))]
    let (live_keyring, codex_home) = (
        crate::provider::codex::keyring::system(),
        CodexStore::default_home_for(&env.home),
    );
    // Tests never reach the real keyring or a `CODEX_HOME` set on the machine running them.
    #[cfg(test)]
    let (live_keyring, codex_home) = (keychain.clone(), env.home.join(".codex"));
    let store = CodexStore::at(
        ctx.root,
        env,
        codex_home,
        keychain,
        live_keyring,
        Tunables::default(),
    );
    #[cfg(test)]
    let store = store.with_system_dir(None);
    store
}

/// Whether a `codex` process runs here. Tests set it per thread.
fn codex_running() -> bool {
    #[cfg(test)]
    {
        tests_support::RUNNING.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        !crate::provider::codex::running::running().is_empty()
    }
}

/// The Codex slots here, plus those only the server has that this machine never declined.
pub(super) fn codex_items<'f>(
    ctx: &'f Context<'_>,
    store: &'f CodexStore,
    key: &SyncKey,
    state: &State,
    remote: &BTreeMap<(String, String), RemoteDoc>,
    skipped: &mut Vec<String>,
) -> Vec<Item<'f>> {
    // Newer tokens a running Codex wrote are captured first (with `rev + 1`), so they go out now.
    if let Err(e) = switch::sync_live(store, codex_running()) {
        skipped.push(format!("Codex live sign-in: {e}"));
    }
    let accounts = match store.list() {
        Ok((accounts, _)) => accounts,
        Err(e) => {
            skipped.push(format!("Codex accounts: {e}"));
            return Vec::new();
        }
    };
    let me = crate::machine::machine_id(ctx.root);
    let leases = lease::read(store);
    let changed_at = modified_at(store);
    let mut items = Vec::new();
    let mut local: HashMap<String, i64> = HashMap::new();
    let mut unreadable = false;
    for account in &accounts {
        let auth = match store.sealed(account) {
            Ok(auth) => auth,
            Err(e) => {
                skipped.push(format!("Codex {}: {e}", account.display()));
                unreadable = true;
                continue;
            }
        };
        let identity = account.identity_key();
        let row_key = row_key(key, &identity);
        local.insert(row_key.clone(), account.num);
        let held = leases.get(&identity).cloned().or_else(|| {
            // No lease known here (a new slot, or sync just turned on): claim it, unconfirmed. It
            // allows a refresh only once the server returns it as this machine's ([`settle`]); a
            // server row with another machine's live lease replaces it in the same pass.
            let claim = (account.credential == Kind::ChatGpt).then(|| Lease {
                by: me.clone(),
                mine: true,
                until: ctx.now + LEASE_TTL_S,
                confirmed: false,
            });
            if let Some(claim) = &claim
                && let Err(e) = lease::record(store, &identity, Some(claim.clone()))
            {
                skipped.push(format!("Codex {} refresh lease: {e}", account.display()));
            }
            claim
        });
        let values = values(account, &auth, held.as_ref(), &me, ctx.now);
        items.push(item(
            ctx,
            store,
            row_key,
            Some(account),
            values,
            changed_at,
            &me,
        ));
    }
    // A slot whose sign-in could not be read here has no row to match, so its server row would
    // look new and be added twice. Import nothing until every sign-in here reads.
    if unreadable {
        return items;
    }
    for ((kind, row_key), r) in remote {
        let theirs = r.doc.values.get("provider").and_then(Value::as_str);
        let seen_before = state.rows.contains_key(&State::row_id(kind, row_key));
        if kind != KIND_PROVIDER_CREDENTIAL
            || theirs != Some(PROVIDER)
            || local.contains_key(row_key)
            || seen_before
        {
            continue;
        }
        items.push(item(
            ctx,
            store,
            row_key.clone(),
            None,
            Values::new(),
            0,
            &me,
        ));
    }
    items
}

/// The key of a slot's row, from [`Account::identity_key`].
pub(super) fn row_key(key: &SyncKey, identity: &str) -> String {
    key.row_key(&format!("{PROVIDER}:{identity}"))
}

/// This machine's copy of a slot's row.
fn values(account: &Account, auth: &AuthJson, held: Option<&Lease>, me: &str, now: i64) -> Values {
    let mut v = Values::new();
    let mut put = |k: &str, value: Value| {
        v.insert(k.to_owned(), value);
    };
    put("provider", PROVIDER.into());
    put("credential", account.credential.name().into());
    put("token", auth.to_compact().into());
    put("rev", account.rev.into());
    put("signedIn", account.signed_in.into());
    if let Some(at) = auth.last_refresh() {
        put("lastRefresh", at.into());
    }
    if let Some(email) = &account.email {
        put("email", email.as_str().into());
    }
    if let Some(plan) = &account.plan {
        put("plan", plan.as_str().into());
    }
    if let Some(alias) = &account.alias {
        put("alias", alias.as_str().into());
    }
    if account.credential == Kind::ChatGpt {
        let (by, until) = held.map_or_else(
            || (me.to_owned(), now + LEASE_TTL_S),
            |l| (l.by.clone(), l.until),
        );
        put(LEASE_BY, by.into());
        put(LEASE_UNTIL, until.into());
    }
    v
}

fn item<'f>(
    ctx: &'f Context<'_>,
    store: &'f CodexStore,
    row_key: String,
    account: Option<&Account>,
    values: Values,
    changed_at: i64,
    me: &str,
) -> Item<'f> {
    let name = account.map_or_else(
        || "Codex account".to_owned(),
        |a| format!("Codex {}", a.name()),
    );
    let num = account.map(|a| a.num);
    let (me_resolve, me_settle) = (me.to_owned(), me.to_owned());
    let now = ctx.now;
    Item {
        kind: KIND_PROVIDER_CREDENTIAL,
        key: row_key,
        name,
        secret: true,
        values,
        changed_at,
        apply: Box::new(move |wanted| apply(store, num, wanted, now)),
        resolve: Some(Box::new(move |mine, theirs| {
            resolve(mine, theirs, &me_resolve, now)
        })),
        settled: Some(Box::new(move |on_server| {
            settle(store, on_server, &me_settle)
        })),
    }
}

/// Record the lease as the server now holds it: confirmed, so this machine may refresh only when
/// the server's row names it.
fn settle(store: &CodexStore, on_server: &Values, me: &str) -> Result<(), SyncError> {
    let Some(identity) = on_server
        .get("token")
        .and_then(Value::as_str)
        .and_then(|t| AuthJson::parse(t).ok())
        .and_then(|a| a.identity().ok())
    else {
        return Ok(());
    };
    let held = match (
        on_server.get(LEASE_BY).and_then(Value::as_str),
        on_server.get(LEASE_UNTIL).and_then(Value::as_i64),
    ) {
        (Some(by), Some(until)) => Some(Lease {
            by: by.to_owned(),
            mine: by == me,
            until,
            confirmed: true,
        }),
        _ => None,
    };
    lease::record(store, &identity.key(), held).map_err(|e| SyncError::Local(e.to_string()))
}

/// The order of two copies of a sign-in: the newer tokens ([`AuthJson::age_cmp`], or the rows'
/// `lastRefresh` when a token can't be read), then `rev`. `rev` alone used to decide, so a machine
/// that only re-saved an old sign-in could outrank a real refresh.
fn rank(a: &Values, b: &Values) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let token = |v: &Values| {
        v.get("token")
            .and_then(Value::as_str)
            .and_then(|t| AuthJson::parse(t).ok())
    };
    let last_refresh = |v: &Values| v.get("lastRefresh").and_then(Value::as_i64);
    let rev = |v: &Values| v.get("rev").and_then(Value::as_u64).unwrap_or(0);
    let by_tokens = match (token(a), token(b)) {
        (Some(x), Some(y)) => x.age_cmp(&y),
        _ => None,
    };
    let by_age = by_tokens.or_else(|| Some(last_refresh(a)?.cmp(&last_refresh(b)?)));
    match by_age {
        Some(o) if o != Ordering::Equal => o,
        _ => rev(a).cmp(&rev(b)),
    }
}

fn copy_sign_in(from: &Values, to: &mut Values) {
    for field in SIGN_IN {
        match from.get(field) {
            Some(value) => to.insert(field.to_owned(), value.clone()),
            None => to.remove(field),
        };
    }
}

/// The lease the row should carry, given the server's: kept while another machine holds it and it
/// has not lapsed; otherwise this machine's, renewed once half of it is used up.
pub(super) fn pick_lease(theirs: &Values, me: &str, now: i64) -> (String, i64) {
    let by = theirs.get(LEASE_BY).and_then(Value::as_str);
    let until = theirs.get(LEASE_UNTIL).and_then(Value::as_i64).unwrap_or(0);
    match by {
        Some(by) if by != me && until > now => (by.to_owned(), until),
        Some(by) if by == me && until - now >= RENEW_BELOW_S => (by.to_owned(), until),
        _ => (me.to_owned(), now + LEASE_TTL_S),
    }
}

/// Both copies as the merge should see them: the newer sign-in on both sides, and one lease.
pub(super) fn resolve(mine: &Values, theirs: &Values, me: &str, now: i64) -> (Values, Values) {
    let (mut mine, mut theirs) = (mine.clone(), theirs.clone());
    match rank(&mine, &theirs) {
        std::cmp::Ordering::Greater => copy_sign_in(&mine, &mut theirs),
        std::cmp::Ordering::Less => copy_sign_in(&theirs, &mut mine),
        std::cmp::Ordering::Equal => {}
    }
    let chatgpt = theirs.get("credential").and_then(Value::as_str) == Some(Kind::ChatGpt.name());
    if chatgpt {
        let (by, until) = pick_lease(&theirs, me, now);
        for side in [&mut mine, &mut theirs] {
            side.insert(LEASE_BY.to_owned(), by.clone().into());
            side.insert(LEASE_UNTIL.to_owned(), until.into());
        }
    }
    (mine, theirs)
}

/// Take a merged row here: its sign-in when it differs, its alias; and the live Codex when the slot
/// is active here. Its lease is recorded by [`settle`].
fn apply(
    store: &CodexStore,
    num: Option<i64>,
    wanted: &Values,
    now: i64,
) -> Result<Skipped, SyncError> {
    let local_err = |e: crate::Error| SyncError::Local(e.to_string());
    let Some(auth) = wanted
        .get("token")
        .and_then(Value::as_str)
        .and_then(|t| AuthJson::parse(t).ok())
    else {
        return Ok(vec![(
            "token".into(),
            "the synced sign-in could not be read".into(),
        )]);
    };
    let synced = Synced {
        auth,
        rev: wanted.get("rev").and_then(Value::as_u64).unwrap_or(0),
        signed_in: wanted
            .get("signedIn")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    };
    let (accounts, active) = store.list().map_err(local_err)?;
    let here = num.and_then(|n| accounts.into_iter().find(|a| a.num == n));
    let changed = match &here {
        Some(a) => {
            a.rev != synced.rev
                || a.signed_in != synced.signed_in
                || store.sealed(a).ok().as_ref() != Some(&synced.auth)
        }
        None => true,
    };
    let account = if changed {
        match store.take_synced(&synced, now) {
            Ok(account) => account,
            Err(e @ crate::Error::Lock(_)) => return Err(local_err(e)),
            Err(e) => return Ok(vec![("account".into(), format!("not taken here: {e}"))]),
        }
    } else {
        here.expect("unchanged only when here")
    };

    let mut skipped = Skipped::new();
    let alias = wanted
        .get("alias")
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty());
    if account.alias.as_deref() != alias {
        match store.set_alias(&account.num.to_string(), alias) {
            Ok(_) => {}
            Err(crate::Error::Validation(_)) => skipped.push((
                "alias".to_owned(),
                "another Codex account here has that name".to_owned(),
            )),
            Err(e) => return Err(local_err(e)),
        }
    }

    if changed && active == Some(account.num) {
        match switch::sync_live(store, codex_running()) {
            Ok(done) => log::debug!("Codex live sign-in after sync: {done:?}"),
            Err(e) => log::warn!("could not update the live Codex sign-in: {e}"),
        }
    }
    Ok(skipped)
}

/// When the registry last changed, as the tiebreak for conflicting aliases.
fn modified_at(store: &CodexStore) -> i64 {
    std::fs::metadata(store.root().join("sequence.json"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
pub(super) mod tests_support {
    thread_local! {
        pub static RUNNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
}
