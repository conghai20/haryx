//! The second brain's pasted tokens as `provider-credential` rows (`docs/second-brain-plan.md`): the
//! GitHub token (`provider: "brain"`), the Notion integration token (`notion`) and the Excalidraw+
//! API key (`excalidraw`), so the machine that runs a connection has its token.
//!
//! Each is end-to-end encrypted like an API key, and the provider is named inside the body, so the
//! server cannot tell it from any other tool's key. gh's token and the WeCoAp link are
//! never synced: each machine reads those fresh. As with other keys, a token removed here after it
//! synced stays removed here. Older HaryX versions ignore rows of a provider they do not know.

use std::collections::BTreeMap;

use serde_json::Value;

use super::crypto::SyncKey;
use super::merge::Values;
use super::state::State;
use super::{Context, Item, KIND_PROVIDER_CREDENTIAL, RemoteDoc, Skipped, SyncError};
use crate::brain::auth::TokenStore;

/// One synced token: its provider word, row identity, row name and keychain label.
struct Token {
    provider: &'static str,
    identity: &'static str,
    name: &'static str,
    label: Option<&'static str>,
}

const TOKENS: [Token; 3] = [
    Token {
        provider: "brain",
        identity: "brain:github-token",
        name: "Second brain GitHub token",
        label: None,
    },
    Token {
        provider: "notion",
        identity: "brain:notion-token",
        name: "Second brain Notion token",
        label: Some(crate::brain::connection::NOTION_TOKEN_LABEL),
    },
    Token {
        provider: "excalidraw",
        identity: "brain:excalidraw-token",
        name: "Second brain Excalidraw+ key",
        label: Some(crate::brain::connection::EXCALIDRAW_TOKEN_LABEL),
    },
];

/// Each token's store, in [`TOKENS`] order.
pub(super) fn token_stores(ctx: &Context<'_>) -> Vec<TokenStore> {
    let (env, keychain) = (ctx.switcher.path_env(), ctx.switcher.keychain.clone());
    TOKENS
        .iter()
        .map(|t| match t.label {
            None => TokenStore::at(ctx.root, env, keychain.clone()),
            Some(label) => TokenStore::labelled(ctx.root, env, keychain.clone(), label),
        })
        .collect()
}

fn values(provider: &str, token: &str) -> Values {
    let mut v = Values::new();
    v.insert("provider".to_owned(), Value::String(provider.to_owned()));
    v.insert("token".to_owned(), Value::String(token.to_owned()));
    v
}

/// Every token's row: the token here, or the server's when this machine has none and never had
/// the row.
pub(super) fn brain_items<'f>(
    stores: &'f [TokenStore],
    key: &SyncKey,
    state: &State,
    remote: &BTreeMap<(String, String), RemoteDoc>,
) -> Vec<Item<'f>> {
    TOKENS
        .iter()
        .zip(stores)
        .flat_map(|(token, store)| token_items(token, store, key, state, remote))
        .collect()
}

fn token_items<'f>(
    token: &Token,
    store: &'f TokenStore,
    key: &SyncKey,
    state: &State,
    remote: &BTreeMap<(String, String), RemoteDoc>,
) -> Vec<Item<'f>> {
    let row_key = key.row_key(token.identity);
    let provider = token.provider;
    let item = |values: Values, changed_at: i64| Item {
        kind: KIND_PROVIDER_CREDENTIAL,
        key: row_key.clone(),
        name: token.name.to_owned(),
        secret: true,
        values,
        changed_at,
        apply: Box::new(move |wanted: &Values| apply(store, wanted)),
        resolve: None,
        settled: None,
    };
    if let Some(secret) = store.get() {
        return vec![item(values(provider, &secret), 0)];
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
