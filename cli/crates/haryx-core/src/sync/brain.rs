//! The second brain's pasted GitHub token as one `provider-credential` row (`docs/second-brain-plan.md`).
//!
//! The token is end-to-end encrypted like an API key, and `provider: "brain"` is named inside the
//! body, so the server cannot tell it from any other tool's key. gh's token and the WeCoAp link are
//! never synced: each machine reads those fresh. As with other keys, a token removed here after it
//! synced stays removed here. Older HaryX versions ignore rows of a provider they do not know.

use std::collections::BTreeMap;

use serde_json::Value;

use super::crypto::SyncKey;
use super::merge::Values;
use super::state::State;
use super::{Context, Item, KIND_PROVIDER_CREDENTIAL, RemoteDoc, Skipped, SyncError};
use crate::brain::auth::TokenStore;

const PROVIDER: &str = "brain";
const IDENTITY: &str = "brain:github-token";

pub(super) fn token_store(ctx: &Context<'_>) -> TokenStore {
    TokenStore::at(
        ctx.root,
        ctx.switcher.path_env(),
        ctx.switcher.keychain.clone(),
    )
}

fn values(token: &str) -> Values {
    let mut v = Values::new();
    v.insert("provider".to_owned(), Value::String(PROVIDER.to_owned()));
    v.insert("token".to_owned(), Value::String(token.to_owned()));
    v
}

/// The token here, or the server's when this machine has none and never had the row.
pub(super) fn brain_items<'f>(
    store: &'f TokenStore,
    key: &SyncKey,
    state: &State,
    remote: &BTreeMap<(String, String), RemoteDoc>,
) -> Vec<Item<'f>> {
    let row_key = key.row_key(IDENTITY);
    let item = |values: Values, changed_at: i64| Item {
        kind: KIND_PROVIDER_CREDENTIAL,
        key: row_key.clone(),
        name: "Second brain GitHub token".to_owned(),
        secret: true,
        values,
        changed_at,
        apply: Box::new(move |wanted: &Values| apply(store, wanted)),
        resolve: None,
        settled: None,
    };
    if let Some(token) = store.get() {
        return vec![item(values(&token), 0)];
    }
    let on_server = remote.contains_key(&(KIND_PROVIDER_CREDENTIAL.to_owned(), row_key.clone()));
    let seen_before = state
        .rows
        .contains_key(&State::row_id(KIND_PROVIDER_CREDENTIAL, &row_key));
    if on_server && !seen_before {
        return vec![item(Values::new(), 0)];
    }
    Vec::new()
}

fn apply(store: &TokenStore, wanted: &Values) -> Result<Skipped, SyncError> {
    let token = wanted
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if token.is_empty() || store.get().as_deref() == Some(token) {
        return Ok(Skipped::new());
    }
    store
        .set(token)
        .map(|()| Skipped::new())
        .map_err(|e| SyncError::Local(e.to_string()))
}
