//! Antigravity account names as `provider-account` rows (`docs/gemini-plan.md`, task 7).
//!
//! Nothing secret and nothing from the token file: a row is `{provider, email, alias?}`, matched
//! across machines by an HMAC of the Google email. A name only travels between machines whose
//! Antigravity profiles are signed in to the same email; a row only the server has creates nothing
//! here. Older HaryX versions ignore the kind.

use std::collections::HashSet;
use std::time::UNIX_EPOCH;

use serde_json::Value;

use super::crypto::SyncKey;
use super::merge::Values;
use super::{Context, Item, KIND_PROVIDER_ACCOUNT, Skipped, SyncError};
use crate::provider::antigravity::AntigravityStore;

const PROVIDER: &str = "antigravity";

/// The Antigravity store beside the Claude accounts this sync works on.
pub(super) fn antigravity_store(ctx: &Context<'_>) -> AntigravityStore {
    AntigravityStore::at(ctx.root, &ctx.switcher.path_env().home)
}

/// The key of an account's row, from its Google email.
pub(super) fn row_key(key: &SyncKey, email: &str) -> String {
    key.row_key(&format!("{PROVIDER}:email:{}", email.to_lowercase()))
}

fn values(email: &str, alias: Option<&str>) -> Values {
    let mut v = Values::new();
    v.insert("provider".to_owned(), Value::String(PROVIDER.to_owned()));
    v.insert("email".to_owned(), Value::String(email.to_owned()));
    if let Some(alias) = alias {
        v.insert("alias".to_owned(), Value::String(alias.to_owned()));
    }
    v
}

/// One item per signed-in local account with a known email, the lowest number winning a shared one.
pub(super) fn antigravity_items<'f>(
    store: &'f AntigravityStore,
    key: &SyncKey,
    skipped: &mut Vec<String>,
) -> Vec<Item<'f>> {
    let mut accounts = match store.list() {
        Ok(accounts) => accounts,
        Err(e) => {
            skipped.push(format!("Antigravity accounts: {e}"));
            return Vec::new();
        }
    };
    accounts.sort_by_key(|a| a.num);
    let changed_at = std::fs::metadata(store.registry_path())
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for account in accounts {
        let Some(email) = store.email(&account).filter(|_| store.signed_in(&account)) else {
            continue;
        };
        let email = email.to_lowercase();
        if !seen.insert(email.clone()) {
            skipped.push(format!(
                "Antigravity {}: {email} is already signed in on another profile here",
                account.display()
            ));
            continue;
        }
        let num = account.num.to_string();
        let name = account.alias.as_deref().map_or_else(
            || "Antigravity account".to_owned(),
            |a| format!("Antigravity {a}"),
        );
        items.push(Item {
            kind: KIND_PROVIDER_ACCOUNT,
            key: row_key(key, &email),
            name,
            secret: false,
            values: values(&email, account.alias.as_deref()),
            changed_at,
            apply: Box::new(move |wanted| apply(store, &num, wanted)),
            resolve: None,
            settled: None,
        });
    }
    items
}

/// Take a merged name here. A name another account here already has is reported, not applied.
fn apply(store: &AntigravityStore, num: &str, wanted: &Values) -> Result<Skipped, SyncError> {
    let alias = wanted
        .get("alias")
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty());
    match store.set_alias(num, alias) {
        Ok(_) => Ok(Skipped::new()),
        Err(crate::Error::Validation(_)) => Ok(vec![(
            "alias".to_owned(),
            "another Antigravity account here has that name".to_owned(),
        )]),
        Err(e) => Err(SyncError::Local(e.to_string())),
    }
}
