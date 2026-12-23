//! Grok, GitHub Copilot CLI and Zed slots as `provider-credential` rows (`docs/new-providers-plan.md`,
//! Sync).
//!
//! One row per account, matched across machines by an HMAC of `<provider>:<identity key>` (user id
//! or GitHub login, never the token). The body is end-to-end encrypted like every row: the sealed
//! sign-in (`token`) is merged as a digest; `identity`, `email`, `plan`, `credential` and `keyHint`
//! travel with it so another machine can take the slot without asking the tool or its server who
//! it is. The tool is named inside the body (`provider`), and older HaryX versions skip the row.
//!
//! Static tokens (Copilot, Zed, Grok API keys): the higher `rev` wins. Rotating ones (Grok OAuth):
//! the later refresh, and the refresh lease (`sync/swap_rows.rs`) so only one machine refreshes a
//! parked copy ([`crate::provider::swap::refresh`]). A newer sign-in for the slot that is active here
//! goes into the live tool only while the tool is not running ([`synced`]); otherwise it waits.
//!
//! As with the other providers, an account removed here after it synced stays removed here, and
//! its row stays on the server for the other machines.

mod apply;
pub(super) mod tools;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::Value;

use super::codex::{LEASE_BY, LEASE_UNTIL};
use super::crypto::SyncKey;
use super::merge::Values;
use super::state::State;
use super::swap_rows::{self, EXPIRES_AT, LEASE_LIVE, ROTATES};
use super::{Context, Item, KIND_PROVIDER_CREDENTIAL, RemoteDoc, SyncError};
use crate::credentials::{KeychainBackend, Tunables};
use crate::provider::Provider;
use crate::provider::lease::{self, LEASE_TTL_S, Lease};
use crate::provider::swap::app::AppControl;
use crate::provider::swap::switch::{self, Swap};
use crate::provider::swap::{Account, Credential, Secret, SwapStore, Tool};
use apply::apply;

/// The tools whose slots sync.
pub(super) const PROVIDERS: [Provider; 4] = [
    Provider::Grok,
    Provider::Copilot,
    Provider::Zed,
    Provider::Kiro,
];

/// One tool's store, adapter and process check, for the items that borrow them.
pub(super) struct SwapSide {
    pub store: SwapStore,
    pub tool: Box<dyn Tool>,
    pub apps: &'static dyn AppControl,
}

impl SwapSide {
    pub(super) fn swap(&self) -> Swap<'_> {
        Swap {
            store: &self.store,
            tool: self.tool.as_ref(),
            apps: self.apps,
        }
    }
}

/// The store, adapter and process check of each tool here; a tool whose adapter cannot be built
/// is reported and left out.
pub(super) fn swap_sides(ctx: &Context<'_>, skipped: &mut Vec<String>) -> Vec<SwapSide> {
    let env = ctx.switcher.path_env();
    let keychain: Arc<dyn KeychainBackend> = ctx.switcher.keychain.clone();
    PROVIDERS
        .into_iter()
        .filter_map(|provider| {
            let store = SwapStore::at(
                ctx.root,
                env,
                provider,
                keychain.clone(),
                Tunables::default(),
            );
            match tools::tool(env, provider) {
                Ok(tool) => Some(SwapSide {
                    store,
                    tool,
                    apps: tools::apps(),
                }),
                Err(e) => {
                    skipped.push(format!("{} accounts: {e}", provider.label()));
                    None
                }
            }
        })
        .collect()
}

pub(super) fn credential_name(c: Credential) -> &'static str {
    match c {
        Credential::Oauth => "oauth",
        Credential::ApiKey => "api_key",
    }
}

/// This machine's copy of a slot's row.
fn values(
    side: &SwapSide,
    account: &Account,
    secret: &Secret,
    lease: Option<&Lease>,
    live_here: bool,
) -> Values {
    let provider = side.store.provider().name();
    let mut v = Values::new();
    let mut put = |k: &str, value: Value| {
        v.insert(k.to_owned(), value);
    };
    put("provider", provider.into());
    put("identity", account.identity.as_str().into());
    put("credential", credential_name(account.credential).into());
    put("token", secret.expose().into());
    put("rev", account.rev.into());
    put("signedIn", account.signed_in.into());
    for (field, text) in [
        ("email", &account.email),
        ("plan", &account.plan),
        ("keyHint", &account.key_hint),
        ("alias", &account.alias),
    ] {
        if let Some(text) = text {
            put(field, text.as_str().into());
        }
    }
    let rotates = side.tool.rotates(secret);
    put(ROTATES, rotates.into());
    if let Some(at) = side.tool.expires_at(secret) {
        put(EXPIRES_AT, at.into());
    }
    if let (true, Some(l)) = (rotates, lease) {
        put(LEASE_BY, l.by.as_str().into());
        put(LEASE_UNTIL, l.until.into());
        put(LEASE_LIVE, (l.mine && live_here).into());
    }
    v
}

/// The slots of one tool here, plus those only the server has that this machine never declined.
pub(super) fn swap_items<'f>(
    ctx: &'f Context<'_>,
    side: &'f SwapSide,
    key: &SyncKey,
    state: &State,
    remote: &BTreeMap<(String, String), RemoteDoc>,
    skipped: &mut Vec<String>,
) -> Vec<Item<'f>> {
    let label = side.store.provider().label();
    // A sign-in the running tool rotated is captured first (with `rev + 1`), so it goes out now.
    // Without slots here the tool's live sign-in (a keychain item, for Zed) is never read.
    let has_slots = side
        .store
        .list()
        .is_ok_and(|(accounts, _)| !accounts.is_empty());
    if has_slots && let Err(e) = switch::settle(side.swap()) {
        skipped.push(format!("{label} live sign-in: {e}"));
    }
    let (accounts, active) = match side.store.list() {
        Ok(list) => list,
        Err(e) => {
            skipped.push(format!("{label} accounts: {e}"));
            return Vec::new();
        }
    };
    let me = crate::machine::machine_id(ctx.root);
    let leases = lease::read(&side.store);
    let mut items = Vec::new();
    let mut local: HashMap<String, i64> = HashMap::new();
    let mut unreadable = false;
    for account in &accounts {
        let secret = match side.store.sealed(account) {
            Ok(secret) => secret,
            Err(e) => {
                skipped.push(format!("{label} #{}: {e}", account.num));
                unreadable = true;
                continue;
            }
        };
        let row_key = row_key(key, side, &account.identity);
        local.insert(row_key.clone(), account.num);
        let live_here = active == Some(account.num);
        let held = leases
            .get(&account.identity)
            .cloned()
            .or_else(|| claim(side, account, &secret, &me, ctx.now, skipped));
        let values = values(side, account, &secret, held.as_ref(), live_here);
        items.push(item(
            ctx,
            side,
            row_key,
            Some(account),
            values,
            &me,
            live_here,
        ));
    }
    // A slot whose sign-in could not be read here has no row to match, so its server row would
    // look new and be added twice. Import nothing until every sign-in here reads.
    if unreadable {
        return items;
    }
    let provider = side.store.provider().name();
    for ((kind, row_key), r) in remote {
        let theirs = r.doc.values.get("provider").and_then(Value::as_str);
        let seen_before = state.rows.contains_key(&State::row_id(kind, row_key));
        if kind != KIND_PROVIDER_CREDENTIAL
            || theirs != Some(provider)
            || local.contains_key(row_key)
            || seen_before
        {
            continue;
        }
        items.push(item(
            ctx,
            side,
            row_key.clone(),
            None,
            Values::new(),
            &me,
            false,
        ));
    }
    items
}

pub(super) fn row_key(key: &SyncKey, side: &SwapSide, identity: &str) -> String {
    key.row_key(&format!("{}:{identity}", side.store.provider().name()))
}

/// No lease known here for a rotating slot (a new slot, or sync just turned on): claim it,
/// unconfirmed. It allows a refresh only once the server returns it as this machine's.
fn claim(
    side: &SwapSide,
    account: &Account,
    secret: &Secret,
    me: &str,
    now: i64,
    skipped: &mut Vec<String>,
) -> Option<Lease> {
    if !side.tool.rotates(secret) {
        return None;
    }
    let claim = Lease {
        by: me.to_owned(),
        mine: true,
        until: now + LEASE_TTL_S,
        confirmed: false,
    };
    if let Err(e) = lease::record(&side.store, &account.identity, Some(claim.clone())) {
        let label = side.store.provider().label();
        skipped.push(format!("{label} #{} refresh lease: {e}", account.num));
    }
    Some(claim)
}

fn item<'f>(
    ctx: &'f Context<'_>,
    side: &'f SwapSide,
    row_key: String,
    account: Option<&Account>,
    values: Values,
    me: &str,
    live_here: bool,
) -> Item<'f> {
    let label = side.store.provider().label();
    let name = account
        .and_then(|a| a.alias.clone().or_else(|| a.email.clone()))
        .map_or_else(|| format!("{label} account"), |n| format!("{label} {n}"));
    let num = account.map(|a| a.num);
    let (me_resolve, me_settle) = (me.to_owned(), me.to_owned());
    let now = ctx.now;
    Item {
        kind: KIND_PROVIDER_CREDENTIAL,
        key: row_key,
        name,
        secret: true,
        values,
        changed_at: modified_at(&side.store),
        apply: Box::new(move |wanted| apply(side, num, wanted, now)),
        resolve: Some(Box::new(move |mine, theirs| {
            swap_rows::resolve(mine, theirs, &me_resolve, live_here, now)
        })),
        settled: Some(Box::new(move |on_server| {
            settle(&side.store, on_server, &me_settle)
        })),
    }
}

/// Record the lease as the server now holds it: confirmed, so this machine refreshes a parked copy
/// only when the server's row names it.
fn settle(store: &SwapStore, on_server: &Values, me: &str) -> Result<(), SyncError> {
    let Some(identity) = on_server.get("identity").and_then(Value::as_str) else {
        return Ok(());
    };
    let held = match (
        swap_rows::rotates(on_server),
        on_server.get(LEASE_BY).and_then(Value::as_str),
        on_server.get(LEASE_UNTIL).and_then(Value::as_i64),
    ) {
        (true, Some(by), Some(until)) => Some(Lease {
            by: by.to_owned(),
            mine: by == me,
            until,
            confirmed: true,
        }),
        _ => None,
    };
    lease::record(store, identity, held).map_err(|e| SyncError::Local(e.to_string()))
}

/// When the registry last changed, as the tiebreak for conflicting aliases.
fn modified_at(store: &SwapStore) -> i64 {
    std::fs::metadata(store.root().join("accounts.json"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}
