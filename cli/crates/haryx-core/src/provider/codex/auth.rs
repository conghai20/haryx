//! Codex's sign-in document (`auth.json`, or the same JSON in a keyring entry): reading it, telling
//! whose it is, and writing rotated tokens into it.
//!
//! The document is kept as JSON, not as a fixed struct, so fields a newer Codex adds survive a round
//! trip through HaryX. Shape (`login/src/auth/storage.rs`, `login/src/token_data.rs`):
//! `{"auth_mode", "OPENAI_API_KEY", "tokens": {"id_token", "access_token", "refresh_token",
//! "account_id"}, "last_refresh"}`. Nothing here prints a token: [`AuthJson`]'s `Debug` is redacted.

use base64::Engine as _;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::Kind;
use crate::{Error, Result};

/// The claim namespace that holds the ChatGPT ids and the plan.
const AUTH_CLAIMS: &str = "https://api.openai.com/auth";
const PROFILE_CLAIMS: &str = "https://api.openai.com/profile";
/// Codex's other saved sign-ins, kept in the live document beside the active one.
const OTHER_SESSIONS: &str = "other_sessions";

/// A Codex sign-in document. Never printed.
#[derive(Clone, PartialEq)]
pub struct AuthJson {
    doc: Map<String, Value>,
}

impl std::fmt::Debug for AuthJson {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AuthJson(<redacted>)")
    }
}

/// Whose a sign-in is. Holds no secret: an API key is known by a hash of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub kind: Kind,
    pub email: Option<String>,
    pub plan: Option<String>,
    /// `chatgpt_account_id`: the workspace (personal or business).
    pub account_id: Option<String>,
    /// `chatgpt_user_id`: the person.
    pub user_id: Option<String>,
    /// The API key's last four characters.
    pub key_hint: Option<String>,
    /// The first 16 hex of the key's SHA-256, to recognise the key again.
    pub key_fingerprint: Option<String>,
}

impl Identity {
    /// One string that is equal exactly when two sign-ins are the same account.
    pub fn key(&self) -> String {
        match self.kind {
            Kind::ChatGpt => format!(
                "chatgpt:{}:{}",
                self.account_id.as_deref().unwrap_or(""),
                self.user_id.as_deref().unwrap_or("")
            ),
            Kind::ApiKey => format!("apikey:{}", self.key_fingerprint.as_deref().unwrap_or("")),
        }
    }

    /// `alice@example.com`, or `API key …1234`, for messages.
    pub fn label(&self) -> String {
        match (&self.email, &self.key_hint) {
            (Some(email), _) => email.clone(),
            (None, Some(hint)) => format!("API key …{hint}"),
            (None, None) => "an unnamed ChatGPT account".into(),
        }
    }
}

/// The parts of an OAuth refresh response that replace stored tokens.
#[derive(Clone, Default)]
pub struct Rotation {
    pub id_token: Option<String>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
}

impl AuthJson {
    /// Parse and check a document: a ChatGPT sign-in whose `id_token` decodes, or an API key.
    pub fn parse(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text.trim())
            .map_err(|e| Error::Validation(format!("the Codex sign-in is not JSON: {e}")))?;
        let Value::Object(doc) = value else {
            return Err(Error::Validation(
                "the Codex sign-in is not a JSON object".into(),
            ));
        };
        let auth = AuthJson { doc };
        auth.identity()?;
        Ok(auth)
    }

    /// An API-key sign-in, as `codex login --with-api-key` writes it.
    pub fn api_key(key: &str) -> Result<Self> {
        let key = validate_key(key)?;
        let doc = json!({
            "auth_mode": "apikey",
            "OPENAI_API_KEY": key,
            "tokens": null,
            "last_refresh": null,
        });
        match doc {
            Value::Object(doc) => Ok(AuthJson { doc }),
            _ => unreachable!("built as an object"),
        }
    }

    /// The document as Codex writes `auth.json`: pretty-printed.
    pub fn to_pretty(&self) -> String {
        let mut text = serde_json::to_string_pretty(&self.doc).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The document as Codex stores it in a keyring: compact.
    pub fn to_compact(&self) -> String {
        serde_json::to_string(&self.doc).unwrap_or_default()
    }

    /// The other sign-ins Codex keeps beside the active one (`other_sessions`,
    /// `login/src/auth/storage/saved_sessions.rs`), each with its own refresh token.
    pub fn other_sessions(&self) -> Option<&Value> {
        self.doc
            .get(OTHER_SESSIONS)
            .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    }

    /// This sign-in alone, without Codex's other sign-ins: what a slot keeps. A slot holding them
    /// would put their refresh tokens back after Codex has rotated them.
    pub fn without_other_sessions(&self) -> AuthJson {
        let mut doc = self.doc.clone();
        doc.remove(OTHER_SESSIONS);
        AuthJson { doc }
    }

    /// This sign-in with `others` as its `other_sessions` (none when `None`).
    pub fn with_other_sessions(&self, others: Option<&Value>) -> AuthJson {
        let mut doc = self.without_other_sessions().doc;
        if let Some(others) = others {
            doc.insert(OTHER_SESSIONS.into(), others.clone());
        }
        AuthJson { doc }
    }

    /// Where Codex got these tokens (`tokens.oauth_provenance`, `login/src/token_data.rs`):
    /// `(issuer, client_id)`, as the file has them. Older sign-ins have none.
    pub fn oauth_provenance(&self) -> Option<(&str, &str)> {
        let p = self.doc.get("tokens")?.get("oauth_provenance")?;
        let field = |k: &str| p.get(k).and_then(Value::as_str);
        Some((field("issuer")?, field("client_id")?))
    }

    pub fn kind(&self) -> Kind {
        let has_tokens = self.doc.get("tokens").is_some_and(Value::is_object);
        if has_tokens {
            Kind::ChatGpt
        } else {
            Kind::ApiKey
        }
    }

    fn token(&self, name: &str) -> Option<&str> {
        self.doc
            .get("tokens")?
            .get(name)?
            .as_str()
            .filter(|s| !s.is_empty())
    }

    pub fn access_token(&self) -> Option<&str> {
        self.token("access_token")
    }

    pub fn refresh_token(&self) -> Option<&str> {
        self.token("refresh_token")
    }

    /// The account id Codex sends as `chatgpt-account-id`: `tokens.account_id`, else the
    /// `id_token`'s `chatgpt_account_id`.
    pub fn account_id(&self) -> Option<String> {
        self.token("account_id")
            .map(str::to_owned)
            .or_else(|| self.identity().ok()?.account_id)
    }

    pub fn openai_api_key(&self) -> Option<&str> {
        self.doc
            .get("OPENAI_API_KEY")?
            .as_str()
            .filter(|s| !s.is_empty())
    }

    /// `last_refresh` as unix seconds.
    pub fn last_refresh(&self) -> Option<i64> {
        let text = self.doc.get("last_refresh")?.as_str()?;
        text.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
    }

    /// When the access token expires (its `exp` claim), unix seconds.
    pub fn access_expires_at(&self) -> Option<i64> {
        self.access_claim("exp")
    }

    fn access_claim(&self, claim: &str) -> Option<i64> {
        decode_jwt(self.access_token()?)?.get(claim)?.as_i64()
    }

    /// Which of two copies of a sign-in holds the newer tokens: by `last_refresh` when both have
    /// one, else by the access token's `iat`, else its `exp`. `None` when nothing compares; callers
    /// then treat neither as newer.
    pub fn age_cmp(&self, other: &AuthJson) -> Option<std::cmp::Ordering> {
        let both = |f: &dyn Fn(&AuthJson) -> Option<i64>| Some(f(self)?.cmp(&f(other)?));
        both(&|a| a.last_refresh())
            .or_else(|| both(&|a| a.access_claim("iat")))
            .or_else(|| both(&|a| a.access_claim("exp")))
    }

    /// Whether these tokens are strictly newer than `other`'s ([`Self::age_cmp`]).
    pub fn is_newer_than(&self, other: &AuthJson) -> bool {
        self.age_cmp(other) == Some(std::cmp::Ordering::Greater)
    }

    /// When these tokens were issued, for ranking copies of one sign-in: `last_refresh`, else the
    /// access token's `iat`.
    pub fn issued_at(&self) -> Option<i64> {
        self.last_refresh().or_else(|| self.access_claim("iat"))
    }

    /// Who the sign-in belongs to. An error for a document HaryX does not manage.
    pub fn identity(&self) -> Result<Identity> {
        match self.kind() {
            Kind::ChatGpt => self.chatgpt_identity(),
            Kind::ApiKey => {
                let key = self.openai_api_key().ok_or_else(|| {
                    let mode = self
                        .doc
                        .get("auth_mode")
                        .and_then(Value::as_str)
                        .unwrap_or("none");
                    Error::Validation(format!(
                        "this Codex sign-in ({mode}) is neither a ChatGPT sign-in nor an API key; \
                         HaryX manages only those"
                    ))
                })?;
                Ok(Identity {
                    kind: Kind::ApiKey,
                    email: None,
                    plan: None,
                    account_id: None,
                    user_id: None,
                    key_hint: Some(key_hint(key)),
                    key_fingerprint: Some(fingerprint(key)),
                })
            }
        }
    }

    fn chatgpt_identity(&self) -> Result<Identity> {
        let bad = || {
            Error::Validation(
                "the Codex sign-in's id_token is not a readable JWT (Codex rejects it too)".into(),
            )
        };
        let id_token = self.token("id_token").ok_or_else(bad)?;
        let claims = decode_jwt(id_token).ok_or_else(bad)?;
        let auth = claims.get(AUTH_CLAIMS);
        let auth_str = |k: &str| {
            auth.and_then(|a| a.get(k))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let email = claims
            .get("email")
            .and_then(Value::as_str)
            .or_else(|| claims.get(PROFILE_CLAIMS)?.get("email")?.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let account_id = auth_str("chatgpt_account_id").or_else(|| {
            self.token("account_id")
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        });
        let user_id = auth_str("chatgpt_user_id").or_else(|| auth_str("user_id"));
        if account_id.is_none() && user_id.is_none() {
            return Err(Error::Validation(
                "the Codex sign-in names no ChatGPT account or user".into(),
            ));
        }
        Ok(Identity {
            kind: Kind::ChatGpt,
            email,
            plan: auth_str("chatgpt_plan_type").map(|p| p.to_ascii_lowercase()),
            account_id,
            user_id,
            key_hint: None,
            key_fingerprint: None,
        })
    }

    /// This document with refreshed tokens, as Codex writes them: each token the response carries
    /// replaces the stored one, and `last_refresh` becomes `now`.
    pub fn rotated(&self, rotation: &Rotation, now: i64) -> Result<Self> {
        let mut doc = self.doc.clone();
        let Some(Value::Object(tokens)) = doc.get_mut("tokens") else {
            return Err(Error::Validation("an API-key sign-in has no tokens".into()));
        };
        let pairs = [
            ("id_token", &rotation.id_token),
            ("access_token", &rotation.access_token),
            ("refresh_token", &rotation.refresh_token),
        ];
        for (name, value) in pairs {
            if let Some(value) = value.as_ref().filter(|v| !v.is_empty()) {
                tokens.insert(name.into(), Value::String(value.clone()));
            }
        }
        let stamp = jiff::Timestamp::from_second(now)
            .map_err(|e| Error::General(e.to_string()))?
            .to_string();
        doc.insert("last_refresh".into(), Value::String(stamp));
        let rotated = AuthJson { doc };
        rotated.identity()?;
        Ok(rotated)
    }
}

/// The payload of a JWT, without checking its signature (as Codex does for the `id_token`).
pub fn decode_jwt(jwt: &str) -> Option<Value> {
    let mut parts = jwt.split('.');
    let (_header, payload, _sig) = (parts.next()?, parts.next()?, parts.next()?);
    let payload = payload.trim_end_matches('=');
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value.is_object().then_some(value)
}

/// Shortest key accepted: OpenAI keys are far longer, and a short one would be mostly visible in
/// the four-character hint.
const MIN_KEY_LEN: usize = 20;

fn validate_key(key: &str) -> Result<String> {
    let key = key.trim();
    if key.len() < MIN_KEY_LEN || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(Error::Validation(format!(
            "that is not an OpenAI API key (one word, {MIN_KEY_LEN} characters at least)"
        )));
    }
    Ok(key.to_owned())
}

pub fn key_hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    chars[chars.len().saturating_sub(4)..].iter().collect()
}

fn fingerprint(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    format!("{digest:x}")[..16].to_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A JWT with `claims` as payload and no real signature.
    pub(crate) fn jwt(claims: &Value) -> String {
        let enc = |v: &Value| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string().as_bytes())
        };
        format!("{}.{}.sig", enc(&json!({"alg": "none"})), enc(claims))
    }

    /// A ChatGPT `auth.json` for `email` in workspace `account`, with token values `tag`.
    pub(crate) fn chatgpt_auth(email: &str, account: &str, user: &str, tag: &str) -> String {
        let id = jwt(&json!({
            "email": email,
            AUTH_CLAIMS: {
                "chatgpt_account_id": account,
                "chatgpt_user_id": user,
                "chatgpt_plan_type": "plus",
            }
        }));
        let access = jwt(&json!({"exp": 2_000_000_000_i64, "tag": tag}));
        json!({
            "auth_mode": "chatgpt",
            "OPENAI_API_KEY": null,
            "tokens": {
                "id_token": id,
                "access_token": access,
                "refresh_token": format!("rt-{tag}"),
                "account_id": account,
            },
            "last_refresh": "2026-12-01T00:00:00Z",
            "future_field": {"kept": true},
        })
        .to_string()
    }

    #[test]
    fn reads_a_chatgpt_identity_and_keeps_unknown_fields() {
        let auth = AuthJson::parse(&chatgpt_auth("a@x.com", "acc-1", "user-1", "t1")).unwrap();
        let id = auth.identity().unwrap();
        assert_eq!(id.kind, Kind::ChatGpt);
        assert_eq!(id.email.as_deref(), Some("a@x.com"));
        assert_eq!(id.plan.as_deref(), Some("plus"));
        assert_eq!(id.key(), "chatgpt:acc-1:user-1");
        assert_eq!(auth.refresh_token(), Some("rt-t1"));
        assert_eq!(auth.account_id().as_deref(), Some("acc-1"));
        assert_eq!(auth.access_expires_at(), Some(2_000_000_000));
        assert_eq!(auth.last_refresh(), Some(1_796_083_200));
        assert!(auth.to_pretty().contains("future_field"));
        assert_eq!(format!("{auth:?}"), "AuthJson(<redacted>)");
    }

    #[test]
    fn a_bad_id_token_or_foreign_mode_is_refused() {
        let bad = json!({"auth_mode": "chatgpt", "tokens": {"id_token": "nope", "access_token": "a",
            "refresh_token": "r"}});
        assert!(AuthJson::parse(&bad.to_string()).is_err());
        let foreign = json!({"auth_mode": "agentIdentity", "OPENAI_API_KEY": null, "tokens": null});
        assert!(AuthJson::parse(&foreign.to_string()).is_err());
        assert!(AuthJson::parse("[]").is_err());
    }

    #[test]
    fn api_keys_are_known_by_hint_and_fingerprint() {
        let auth = AuthJson::api_key("  sk-proj-abcdefghijklmnop1234 ").unwrap();
        let id = auth.identity().unwrap();
        assert_eq!(id.kind, Kind::ApiKey);
        assert_eq!(id.key_hint.as_deref(), Some("1234"));
        assert_eq!(id.key_fingerprint.as_ref().unwrap().len(), 16);
        assert!(!id.key().contains("sk-proj"));
        let reparsed = AuthJson::parse(&auth.to_pretty()).unwrap();
        assert_eq!(reparsed.identity().unwrap(), id);
        assert!(AuthJson::api_key("short").is_err());
    }

    #[test]
    fn rotation_replaces_only_the_tokens_given() {
        let auth = AuthJson::parse(&chatgpt_auth("a@x.com", "acc-1", "user-1", "t1")).unwrap();
        let rotation = Rotation {
            refresh_token: Some("rt-new".into()),
            ..Default::default()
        };
        let rotated = auth.rotated(&rotation, 1_800_000_000).unwrap();
        assert_eq!(rotated.refresh_token(), Some("rt-new"));
        assert_eq!(rotated.access_token(), auth.access_token());
        assert_eq!(rotated.last_refresh(), Some(1_800_000_000));
        assert_eq!(rotated.identity().unwrap(), auth.identity().unwrap());
    }
}
