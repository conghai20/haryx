//! Accounts of the tools besides Claude Code, as `provider-credential` rows (`docs/gemini-plan.md`).
//!
//! One row per Gemini CLI account: the key or Vertex project (the key end-to-end encrypted, and
//! merged as a digest like a Claude token), and its alias. The tool is named inside the body, so the
//! server cannot tell which tools a user has. Older HaryX versions ignore the kind.
//!
//! A row is matched across machines by an HMAC of what the account is (its key, or its Vertex
//! project and location), since account numbers differ per machine. As with Claude tokens, an
//! account removed here after it synced stays removed here.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::Value;

use super::crypto::SyncKey;
use super::merge::Values;
use super::state::State;
use super::{Context, Item, KIND_PROVIDER_CREDENTIAL, RemoteDoc, Skipped, SyncError};
use crate::credentials::{KeychainBackend, Tunables};
use crate::provider::gemini::{Account, GeminiStore, NewAccount, Vertex};

const PROVIDER: &str = "gemini";

/// The Gemini store beside the Claude accounts this sync works on.
pub(super) fn gemini_store(ctx: &Context<'_>) -> GeminiStore {
    let env = ctx.switcher.path_env();
    let keychain: Arc<dyn KeychainBackend> = ctx.switcher.keychain.clone();
    GeminiStore::at(
        ctx.root,
        env,
        GeminiStore::default_home_for(&env.home),
        keychain,
        Tunables::default(),
    )
}

/// What makes an account the same account on another machine.
pub(super) fn identity(account: &Account, key: &str) -> String {
    match (&account.vertex, key) {
        (_, key) if !key.is_empty() => format!("{PROVIDER}:key:{key}"),
        (Some(v), _) => format!("{PROVIDER}:vertex:{}|{}", v.project, v.location),
        (None, _) => format!("{PROVIDER}:account:{}", account.num),
    }
}

fn values(account: &Account, key: &str) -> Values {
    let mut v = Values::new();
    let mut put = |k: &str, value: &str| {
        v.insert(k.to_owned(), Value::String(value.to_owned()));
    };
    put("provider", PROVIDER);
    put("credential", account.credential.name());
    if !key.is_empty() {
        put("token", key);
    }
    if let Some(alias) = &account.alias {
        put("alias", alias);
    }
    if let Some(vertex) = &account.vertex {
        put("project", &vertex.project);
        put("location", &vertex.location);
    }
    v
}

/// The Gemini accounts here, plus those only the server has that this machine never declined.
pub(super) fn gemini_items<'f>(
    ctx: &'f Context<'_>,
    store: &'f GeminiStore,
    key: &SyncKey,
    state: &State,
    remote: &BTreeMap<(String, String), RemoteDoc>,
    skipped: &mut Vec<String>,
) -> Vec<Item<'f>> {
    let accounts = match store.list() {
        Ok((accounts, _)) => accounts,
        Err(e) => {
            skipped.push(format!("Gemini accounts: {e}"));
            return Vec::new();
        }
    };
    let changed_at = modified_at(store);
    let mut items = Vec::new();
    let mut local: HashMap<String, i64> = HashMap::new();
    let mut unreadable = false;
    for account in &accounts {
        let secret = match store.stored_key(account) {
            Ok(secret) => secret,
            Err(e) => {
                skipped.push(format!("Gemini {}: {e}", account.display()));
                unreadable = true;
                continue;
            }
        };
        let row_key = key.row_key(&identity(account, &secret));
        local.insert(row_key.clone(), account.num);
        items.push(item(
            ctx,
            store,
            row_key,
            Some(account.num),
            values(account, &secret),
            changed_at,
        ));
    }
    // An account whose key could not be read here has no row key, so its server row would look
    // new and be added a second time. Import nothing until every key here reads.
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
        items.push(item(ctx, store, row_key.clone(), None, Values::new(), 0));
    }
    items
}

/// When the registry last changed, as the tiebreak for conflicting aliases.
fn modified_at(store: &GeminiStore) -> i64 {
    std::fs::metadata(store.root().join("accounts.json"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

fn item<'f>(
    ctx: &'f Context<'_>,
    store: &'f GeminiStore,
    row_key: String,
    num: Option<i64>,
    values: Values,
    changed_at: i64,
) -> Item<'f> {
    let name = values
        .get("alias")
        .and_then(Value::as_str)
        .map_or_else(|| "Gemini account".to_owned(), |a| format!("Gemini {a}"));
    Item {
        kind: KIND_PROVIDER_CREDENTIAL,
        key: row_key,
        name,
        secret: true,
        values,
        changed_at,
        apply: Box::new(move |wanted| apply(store, num, wanted, ctx.now)),
        resolve: None,
        settled: None,
    }
}

/// Take a merged row here: rename an account that exists, or add one only the server had.
fn apply(
    store: &GeminiStore,
    num: Option<i64>,
    wanted: &Values,
    now: i64,
) -> Result<Skipped, SyncError> {
    let text = |f: &str| wanted.get(f).and_then(Value::as_str).unwrap_or_default();
    let alias = Some(text("alias")).filter(|a| !a.is_empty());
    let local = |e: crate::Error| SyncError::Local(e.to_string());
    let alias_taken = || {
        vec![(
            "alias".to_owned(),
            "another Gemini account here has that name".to_owned(),
        )]
    };
    if let Some(num) = num {
        return match store.set_alias(&num.to_string(), alias) {
            Ok(_) => Ok(Skipped::new()),
            Err(crate::Error::Validation(_)) => Ok(alias_taken()),
            Err(e) => Err(local(e)),
        };
    }
    let key = Some(text("token").to_owned()).filter(|k| !k.is_empty());
    let new = match text("credential") {
        "api_key" => match key {
            Some(key) => NewAccount::ApiKey { key },
            None => return Ok(vec![("token".into(), "a synced key had no value".into())]),
        },
        "vertex" => NewAccount::Vertex {
            vertex: Vertex {
                project: text("project").to_owned(),
                location: text("location").to_owned(),
            },
            key,
        },
        other => {
            return Ok(vec![(
                "credential".into(),
                format!("'{other}' needs a newer HaryX"),
            )]);
        }
    };
    // A row this machine cannot take is reported and left on the server; it never stops the rest
    // of the sync. Only a lock it could not get is an error, and the next pass tries again.
    let cannot = |e: crate::Error| vec![("account".to_owned(), format!("not added here: {e}"))];
    match store.add(new.clone(), alias, now) {
        Ok(_) => Ok(Skipped::new()),
        Err(crate::Error::Validation(_)) if alias.is_some() => match store.add(new, None, now) {
            Ok(_) => Ok(alias_taken()),
            Err(e @ crate::Error::Lock(_)) => Err(local(e)),
            Err(e) => Ok(cannot(e)),
        },
        Err(e @ crate::Error::Lock(_)) => Err(local(e)),
        Err(e) => Ok(cannot(e)),
    }
}
