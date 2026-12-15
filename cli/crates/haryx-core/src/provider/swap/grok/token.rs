//! Refreshing a Grok OAuth sign-in: a form `POST https://auth.x.ai/oauth2/token` with
//! `grant_type=refresh_token`, `client_id` and `refresh_token`. Grok rotates the refresh token, so
//! the caller ([`crate::provider::swap::refresh`]) seals the answer before use. Never logs a token
//! or a response body.

use std::time::Duration;

use serde_json::{Map, Value};

use super::{CLIENT_ID, text};
use crate::oauth::http::{self, FetchError};
use crate::provider::swap::refresh::RefreshError;

pub const TOKEN_URL: &str = "https://auth.x.ai/oauth2/token";
const TIMEOUT: Duration = Duration::from_secs(30);
/// Grok refreshes this long before expiry (grok-build `model.rs`, early invalidation).
const MARGIN_S: i64 = 300;

/// When the access token expires, unix seconds.
pub fn expires_at(map: &Map<String, Value>) -> Option<i64> {
    text(map, "expires_at")?
        .parse::<jiff::Timestamp>()
        .ok()
        .map(|t| t.as_second())
}

/// An OAuth sign-in with a refresh token: one whose refresh token rotates.
pub fn rotates(map: &Map<String, Value>) -> bool {
    text(map, "auth_mode") != Some("api_key") && text(map, "refresh_token").is_some()
}

/// An OAuth sign-in with a refresh token whose access token expires within the margin.
pub fn needs_refresh(map: &Map<String, Value>, now: i64) -> bool {
    rotates(map) && expires_at(map).is_some_and(|exp| exp - now <= MARGIN_S)
}

/// `application/x-www-form-urlencoded`.
fn form(pairs: &[(&str, &str)]) -> String {
    let enc = |s: &str| {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// The entry with fresh `key`, `refresh_token` and `expires_at`; every other field kept.
pub fn refresh(
    url: &str,
    mut map: Map<String, Value>,
    now: i64,
) -> Result<Map<String, Value>, RefreshError> {
    let refresh_token = text(&map, "refresh_token")
        .ok_or_else(|| RefreshError::Spent("this Grok sign-in has no refresh token".into()))?
        .to_owned();
    let client_id = text(&map, "oidc_client_id").unwrap_or(CLIENT_ID).to_owned();
    let body = form(&[
        ("grant_type", "refresh_token"),
        ("client_id", &client_id),
        ("refresh_token", &refresh_token),
    ]);
    let headers = [
        ("content-type", "application/x-www-form-urlencoded"),
        ("accept", "application/json"),
    ];
    let answer = match http::post_no_redirect(url, &headers, body.as_bytes(), TIMEOUT) {
        Ok(resp) => resp
            .json()
            .map_err(|_| RefreshError::Transient("Grok's refresh answer is not JSON".into()))?,
        Err(FetchError::Http { status, body, .. }) => return Err(classify(status, &body)),
        Err(e) => return Err(RefreshError::Transient(format!("Grok refresh failed: {e}"))),
    };
    let access = answer
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RefreshError::Transient("Grok's refresh answer has no token".into()))?;
    map.insert("key".into(), access.into());
    if let Some(rt) = answer
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        map.insert("refresh_token".into(), rt.into());
    }
    if let Some(secs) = answer.get("expires_in").and_then(Value::as_i64)
        && let Ok(at) = jiff::Timestamp::from_second(now + secs)
    {
        map.insert("expires_at".into(), at.to_string().into());
    }
    Ok(map)
}

/// `invalid_grant` or 401: the refresh token is spent (rotated elsewhere, or revoked).
pub fn classify(status: u16, body: &[u8]) -> RefreshError {
    let code = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned));
    if status == 401 || code.as_deref() == Some("invalid_grant") {
        RefreshError::Spent(format!(
            "Grok refused the refresh ({}); sign in again",
            code.unwrap_or_else(|| format!("HTTP {status}"))
        ))
    } else {
        RefreshError::Transient(format!("Grok refresh failed: HTTP {status}"))
    }
}
