//! Refreshing the tokens of **inactive** slots, as Codex refreshes its own
//! (`login/src/auth/manager.rs`): `POST <issuer>/oauth/token`, at OpenAI unless the sign-in names
//! another OpenAI issuer ([`refresh_target`]).
//!
//! A refresh revokes the refresh token it used, so the rotated tokens are sealed into the slot
//! before the access token is used for anything. The active slot is never refreshed here: Codex
//! owns the live tokens, and HaryX captures them instead ([`super::switch`]).

use std::time::Duration;

use serde_json::{Value, json};

use super::auth::{AuthJson, Rotation};
use super::store::{Account, CodexStore};
use crate::Error;
use crate::oauth::{FetchError, http};

/// Codex's OAuth client ID (`login/src/auth/manager.rs`, `CLIENT_ID`).
pub const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
pub const AUTH_BASE: &str = "https://auth.openai.com";
pub const CHATGPT_BASE: &str = "https://chatgpt.com/backend-api";
const TIMEOUT: Duration = Duration::from_secs(20);
/// Codex refreshes when the access token expires within this many seconds…
const EXPIRY_MARGIN_S: i64 = 5 * 60;
/// …or when the last refresh is older than this.
const MAX_AGE_S: i64 = 8 * 86_400;
/// Error codes that mean the refresh token is gone for good.
const PERMANENT_CODES: &[&str] = &[
    "refresh_token_expired",
    "refresh_token_reused",
    "refresh_token_invalidated",
];

/// The OpenAI hosts HaryX talks to. Tests point them at a local server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    pub auth: String,
    pub chatgpt: String,
}

impl Endpoints {
    pub fn openai() -> Self {
        Endpoints {
            auth: AUTH_BASE.into(),
            chatgpt: CHATGPT_BASE.into(),
        }
    }

    /// OpenAI's. Debug builds (tests, local development) honour `HARYX_CODEX_AUTH_URL` /
    /// `HARYX_CODEX_CHATGPT_URL`; a release build ignores them, so nothing in the environment can
    /// send refresh tokens or access tokens to another host.
    pub fn from_env() -> Self {
        if !cfg!(debug_assertions) {
            return Self::openai();
        }
        let var = |name: &str, default: &str| {
            std::env::var(name)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| default.to_owned())
                .trim_end_matches('/')
                .to_owned()
        };
        Endpoints {
            auth: var("HARYX_CODEX_AUTH_URL", AUTH_BASE),
            chatgpt: var("HARYX_CODEX_CHATGPT_URL", CHATGPT_BASE),
        }
    }
}

/// Why a refresh failed.
#[derive(Debug, PartialEq)]
pub enum RefreshError {
    /// The refresh token is dead: the slot needs "Sign in again".
    Permanent(String),
    /// Try again later.
    Transient(String),
}

impl std::fmt::Display for RefreshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RefreshError::Permanent(m) | RefreshError::Transient(m) => f.write_str(m),
        }
    }
}

/// Whether Codex would refresh this sign-in now.
pub fn needs_refresh(auth: &AuthJson, now: i64) -> bool {
    let expiring = auth
        .access_expires_at()
        .is_none_or(|exp| exp - now <= EXPIRY_MARGIN_S);
    let stale = auth.last_refresh().is_none_or(|at| now - at >= MAX_AGE_S);
    expiring || stale
}

/// How often sealing rotated tokens is tried before the refresh reports failure.
const SEAL_ATTEMPTS: u32 = 3;
const SEAL_RETRY_DELAY: Duration = Duration::from_millis(200);

/// The slot's sign-in, refreshed first when Codex would refresh it. Refuses the active slot and
/// API keys. A permanent failure marks the slot signed out.
///
/// The refresh runs under the slot's lock ([`CodexStore::slot_lock`]), which a switch to the slot
/// also takes: the slot and its sealed copy are read again once the lock is held, so a refresh
/// another process finished meanwhile is used rather than repeated with a spent token.
pub fn fresh_sign_in(
    store: &CodexStore,
    account: &Account,
    endpoints: &Endpoints,
    now: i64,
) -> std::result::Result<AuthJson, RefreshError> {
    let transient = |e: Error| RefreshError::Transient(e.to_string());
    let auth = store.sealed(account).map_err(transient)?;
    if !account.signed_in {
        return Err(signed_out(account));
    }
    if !needs_refresh(&auth, now) {
        return Ok(auth);
    }
    let _lock = store.slot_lock(account.num).map_err(transient)?;
    let (accounts, active) = store.list().map_err(transient)?;
    let account = accounts
        .into_iter()
        .find(|a| a.num == account.num)
        .ok_or_else(|| {
            RefreshError::Transient(format!("Codex account #{} is gone", account.num))
        })?;
    let auth = store.sealed(&account).map_err(transient)?;
    if !account.signed_in {
        return Err(signed_out(&account));
    }
    if !needs_refresh(&auth, now) {
        return Ok(auth);
    }
    if active == Some(account.num) {
        return Err(RefreshError::Transient(
            "the active Codex account is refreshed by Codex, not HaryX".into(),
        ));
    }
    if !super::lease::may_refresh(store, &account, now) {
        return Err(RefreshError::Transient(
            "another of your machines refreshes this Codex account; its sync brings the new sign-in"
                .into(),
        ));
    }
    let refresh_token = auth
        .refresh_token()
        .ok_or_else(|| RefreshError::Permanent("this Codex sign-in has no refresh token".into()))?;
    let (url, client_id) = refresh_target(&auth, endpoints);
    match request(&url, &client_id, refresh_token) {
        Ok(rotation) => {
            let rotated = auth.rotated(&rotation, now).map_err(transient)?;
            // Sealed before use: the old refresh token is already revoked.
            seal_rotation(store, &account, &rotated)?;
            Ok(rotated)
        }
        Err(RefreshError::Permanent(why)) => {
            // A writer outside the lock (sync, or a capture of the live sign-in) may have sealed
            // newer tokens while the request ran: those are not the spent ones.
            if let Some(newer) = store
                .sealed(&account)
                .ok()
                .filter(|s| s.refresh_token() != Some(refresh_token))
            {
                return Ok(newer);
            }
            if let Err(e) = store.set_signed_in(account.num, false) {
                log::warn!(
                    "could not mark Codex account {} signed out: {e}",
                    account.num
                );
            }
            Err(RefreshError::Permanent(why))
        }
        Err(e) => Err(e),
    }
}

fn signed_out(account: &Account) -> RefreshError {
    RefreshError::Permanent(format!(
        "Codex account {} is signed out; sign in again",
        account.display()
    ))
}

/// Seal rotated tokens, retrying: the refresh token used is already revoked, so failing here
/// loses the sign-in. The final failure is reported, never swallowed.
fn seal_rotation(
    store: &CodexStore,
    account: &Account,
    rotated: &AuthJson,
) -> std::result::Result<(), RefreshError> {
    let mut last = None;
    for attempt in 0..SEAL_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(SEAL_RETRY_DELAY);
        }
        match store.store_rotation(account.num, rotated) {
            Ok(_) => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    let e = last.map_or_else(String::new, |e| e.to_string());
    log::error!(
        "Codex account {} was refreshed but its new tokens could not be saved: {e}",
        account.num
    );
    Err(RefreshError::Transient(format!(
        "Codex account {} was refreshed but its new tokens could not be saved ({e}); \
         if it shows signed out, sign in again",
        account.display()
    )))
}

/// Where to refresh `auth`, and as which client: `(token URL, client ID)`. Codex refreshes at the
/// issuer that gave the token, with the client ID it used (`tokens.oauth_provenance`,
/// `refresh_token_endpoint` in `login/src/auth/manager.rs`); without one, at OpenAI's with Codex's
/// client ID. Codex follows any issuer; HaryX follows one only on an OpenAI host over HTTPS, so a
/// file can't send a refresh token anywhere else. A debug build's stub endpoint
/// ([`Endpoints::from_env`]) wins, as Codex's own override does.
pub fn refresh_target(auth: &AuthJson, endpoints: &Endpoints) -> (String, String) {
    let recorded = auth
        .oauth_provenance()
        .and_then(|(issuer, client)| Some((openai_issuer(issuer)?, valid_client_id(client)?)));
    let Some((issuer, client)) = recorded else {
        return (
            format!("{}/oauth/token", endpoints.auth),
            CLIENT_ID.to_owned(),
        );
    };
    let base = if endpoints.auth == AUTH_BASE {
        issuer
    } else {
        endpoints.auth.as_str()
    };
    (format!("{base}/oauth/token"), client.to_owned())
}

/// `issuer` without a trailing `/`, when it is `https://openai.com` or `https://<name>.openai.com`
/// with no user, port, path, query or fragment.
fn openai_issuer(issuer: &str) -> Option<&str> {
    let issuer = issuer.trim_end_matches('/');
    let host = issuer.strip_prefix("https://")?;
    let is_host = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
    let openai = host == "openai.com" || host.ends_with(".openai.com");
    (is_host && openai && !host.starts_with('.') && !host.contains("..")).then_some(issuer)
}

/// `client` when it looks like an OAuth client ID (`app_…`): letters, digits, `_` and `-`.
fn valid_client_id(client: &str) -> Option<&str> {
    let ok = !client.is_empty()
        && client.len() <= 128
        && client
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then_some(client)
}

/// One refresh request. Never logs the tokens or the response body.
fn request(
    url: &str,
    client_id: &str,
    refresh_token: &str,
) -> std::result::Result<Rotation, RefreshError> {
    let body = json!({
        "client_id": client_id,
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
    })
    .to_string();
    let headers = [("Content-Type", "application/json")];
    match http::post_no_redirect(url, &headers, body.as_bytes(), TIMEOUT) {
        Ok(resp) => {
            let v = resp
                .json()
                .map_err(|_| RefreshError::Transient("the refresh answer is not JSON".into()))?;
            let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
            let rotation = Rotation {
                id_token: text("id_token"),
                access_token: text("access_token"),
                refresh_token: text("refresh_token"),
            };
            if rotation.access_token.is_none() {
                return Err(RefreshError::Transient(
                    "the refresh answer has no access token".into(),
                ));
            }
            Ok(rotation)
        }
        Err(FetchError::Http { status, body, .. }) => Err(classify(status, &body)),
        Err(e) => Err(RefreshError::Transient(format!("refresh failed: {e}"))),
    }
}

/// Codex's rule: 401, a known revoked-token code, or `400 invalid_grant` is permanent.
pub fn classify(status: u16, body: &[u8]) -> RefreshError {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let code = v
        .get("error")
        .and_then(Value::as_str)
        .or_else(|| v.get("error")?.get("code")?.as_str())
        .or_else(|| v.get("code")?.as_str())
        .map(str::to_ascii_lowercase);
    let known = code
        .as_deref()
        .is_some_and(|c| PERMANENT_CODES.contains(&c));
    let invalid_grant = status == 400 && code.as_deref() == Some("invalid_grant");
    if status == 401 || known || invalid_grant {
        RefreshError::Permanent(format!(
            "the sign-in was revoked ({}); sign in again",
            code.as_deref().unwrap_or("401")
        ))
    } else {
        RefreshError::Transient(format!("refresh failed: HTTP {status}"))
    }
}

#[cfg(test)]
mod tests;
