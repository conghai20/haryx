//! A Kiro sign-in as HaryX moves it: the IDE's files and kiro-cli's rows, one JSON object.
//!
//! ```json
//! { "ide": { "token": {…}, "connection": {…}, "registration": {…} },
//!   "cli": { "kirocli:social:token": "<row text>", … } }
//! ```
//!
//! - `ide.token` is `~/.aws/sso/cache/kiro-auth-token.json` (`accessToken`, `refreshToken`,
//!   `expiresAt`, `authMethod` `social` or `IdC`, `provider`, `profileArn`; IdC adds
//!   `clientIdHash` and `region`). `connection` is `kiro-connection.json` beside it, and
//!   `registration` the IdC client registration `<clientIdHash>.json` (`clientId`,
//!   `clientSecret`), needed to refresh an IdC sign-in.
//! - `cli` is kiro-cli's `auth_kv` rows (`data.sqlite3`); a token row is JSON text in snake case
//!   (`access_token`, `refresh_token`, `expires_at`, `profile_arn`).
//!
//! Either side may be missing: a slot holds the IDE's sign-in, kiro-cli's, or both of one
//! account. Fields HaryX does not know are kept as they are.

use serde_json::{Map, Value};

use super::super::tool::Secret;
use crate::error::{Error, Result};

/// kiro-cli's sign-in rows (kiro-cli 3.x `auth_kv`): the token of each way in, and the Builder
/// ID / IAM Identity Center device registration.
pub const CLI_KEYS: &[&str] = &[
    "kirocli:social:token",
    "kirocli:odic:token",
    "kirocli:odic:device-registration",
    "kirocli:external-idp:token",
];
/// The rows that carry a token, in the order HaryX reads who the sign-in is from.
const CLI_TOKEN_KEYS: &[&str] = &[
    "kirocli:social:token",
    "kirocli:odic:token",
    "kirocli:external-idp:token",
];

/// The IDE side.
#[derive(Clone, PartialEq)]
pub struct Ide {
    pub token: Map<String, Value>,
    pub connection: Option<Map<String, Value>>,
    pub registration: Option<Map<String, Value>>,
}

/// One Kiro sign-in.
#[derive(Clone, Default, PartialEq)]
pub struct SignIn {
    pub ide: Option<Ide>,
    /// kiro-cli's rows, `{key: row text}`.
    pub cli: Option<Map<String, Value>>,
}

/// What a request needs from a sign-in, and when its access token expires.
#[derive(Clone, PartialEq)]
pub struct Bearer {
    pub access: String,
    pub profile_arn: Option<String>,
    pub expires_at: Option<i64>,
    pub refreshable: bool,
}

// Debug never shows a token, a refresh token or a client secret: only which parts are there.
impl std::fmt::Debug for Ide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ide")
            .field("auth_method", &text(&self.token, "authMethod"))
            .field("connection", &self.connection.is_some())
            .field("registration", &self.registration.is_some())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cli = self
            .cli
            .as_ref()
            .map(|rows| rows.keys().cloned().collect::<Vec<_>>());
        f.debug_struct("SignIn")
            .field("ide", &self.ide)
            .field("cli", &cli)
            .finish()
    }
}

impl std::fmt::Debug for Bearer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bearer")
            .field("expires_at", &self.expires_at)
            .field("refreshable", &self.refreshable)
            .finish_non_exhaustive()
    }
}

/// A non-empty string field.
pub fn text<'a>(map: &'a Map<String, Value>, field: &str) -> Option<&'a str> {
    map.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// An RFC 3339 time as unix seconds.
pub fn seconds(at: &str) -> Option<i64> {
    at.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}

/// Whether an IDE token file is one Kiro can use: an access and a refresh token.
pub fn is_ide_token(token: &Map<String, Value>) -> bool {
    text(token, "accessToken").is_some() && text(token, "refreshToken").is_some()
}

/// The `clientIdHash` of an IdC token, when it is safe to put in a file name: Kiro's SHA-1 hex.
/// Anything else (a synced value from another machine is not trusted) is ignored.
pub fn client_id_hash(token: &Map<String, Value>) -> Option<&str> {
    text(token, "clientIdHash")
        .filter(|h| (16..=64).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether `reg` is an IdC client registration and nothing more: a client id and secret, and no
/// tokens. The file name only says which registration, so a crafted one could otherwise put a
/// sign-in into another tool's file in the same folder (the AWS CLI's SSO token cache).
pub fn is_registration(reg: &Map<String, Value>) -> bool {
    text(reg, "clientId").is_some()
        && text(reg, "clientSecret").is_some()
        && !["accessToken", "refreshToken"]
            .iter()
            .any(|k| reg.contains_key(*k))
}

/// A kiro-cli token row's JSON.
pub fn cli_token(rows: &Map<String, Value>) -> Option<(&'static str, Map<String, Value>)> {
    CLI_TOKEN_KEYS.iter().find_map(|key| {
        let row = rows.get(*key)?.as_str()?;
        match serde_json::from_str::<Value>(row) {
            Ok(Value::Object(map)) if text(&map, "access_token").is_some() => Some((*key, map)),
            _ => None,
        }
    })
}

fn object(value: Option<&Value>) -> Option<Map<String, Value>> {
    value.and_then(Value::as_object).cloned()
}

impl SignIn {
    /// Parse a sealed or live sign-in. Errors for text that is not one HaryX can switch to.
    pub fn parse(secret: &Secret) -> Result<SignIn> {
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(secret.expose()) else {
            return Err(Error::Validation("not a Kiro sign-in".into()));
        };
        let ide = match map.get("ide") {
            None | Some(Value::Null) => None,
            Some(Value::Object(ide)) => {
                let token = object(ide.get("token"))
                    .filter(is_ide_token)
                    .ok_or_else(|| {
                        Error::Validation("a Kiro IDE sign-in without its tokens".into())
                    })?;
                Some(Ide {
                    token,
                    connection: object(ide.get("connection")),
                    registration: object(ide.get("registration")).filter(is_registration),
                })
            }
            Some(_) => return Err(Error::Validation("not a Kiro sign-in".into())),
        };
        let cli = match map.get("cli") {
            None | Some(Value::Null) => None,
            Some(Value::Object(rows)) => {
                let known = rows
                    .iter()
                    .all(|(k, v)| CLI_KEYS.contains(&k.as_str()) && v.is_string());
                if !known || cli_token(rows).is_none() {
                    return Err(Error::Validation(
                        "a kiro-cli sign-in HaryX cannot read".into(),
                    ));
                }
                Some(rows.clone())
            }
            Some(_) => return Err(Error::Validation("not a Kiro sign-in".into())),
        };
        if ide.is_none() && cli.is_none() {
            return Err(Error::Validation("an empty Kiro sign-in".into()));
        }
        Ok(SignIn { ide, cli })
    }

    /// The sign-in as the text HaryX seals. Keys are sorted, so the same sign-in always gives the
    /// same text (a slot that already holds the live sign-in is found by comparing them).
    pub fn to_secret(&self) -> Secret {
        let mut out = Map::new();
        if let Some(ide) = &self.ide {
            let mut side = Map::new();
            side.insert("token".into(), Value::Object(ide.token.clone()));
            if let Some(c) = &ide.connection {
                side.insert("connection".into(), Value::Object(c.clone()));
            }
            if let Some(r) = &ide.registration {
                side.insert("registration".into(), Value::Object(r.clone()));
            }
            out.insert("ide".into(), Value::Object(side));
        }
        if let Some(rows) = &self.cli {
            out.insert("cli".into(), Value::Object(rows.clone()));
        }
        Secret::new(Value::Object(out).to_string())
    }

    /// The token requests use: the IDE's, else kiro-cli's.
    pub fn bearer(&self) -> Option<Bearer> {
        if let Some(ide) = &self.ide {
            return Some(Bearer {
                access: text(&ide.token, "accessToken")?.to_owned(),
                profile_arn: text(&ide.token, "profileArn").map(str::to_owned),
                expires_at: text(&ide.token, "expiresAt").and_then(seconds),
                refreshable: true,
            });
        }
        let (_, row) = cli_token(self.cli.as_ref()?)?;
        Some(Bearer {
            access: text(&row, "access_token")?.to_owned(),
            profile_arn: text(&row, "profile_arn").map(str::to_owned),
            expires_at: text(&row, "expires_at").and_then(seconds),
            refreshable: text(&row, "refresh_token").is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    pub fn ide_token(access: &str, refresh: &str, expires: &str) -> Value {
        json!({
            "accessToken": access, "refreshToken": refresh, "expiresAt": expires,
            "authMethod": "social", "provider": "Google",
            "profileArn": "arn:aws:codewhisperer:us-east-1:111122223333:profile/P",
        })
    }

    fn cli_row(access: &str) -> String {
        json!({
            "access_token": access, "refresh_token": "aor-cli", "provider": "google",
            "expires_at": "2026-12-16T05:00:00Z",
            "profile_arn": "arn:aws:codewhisperer:us-east-1:111122223333:profile/P",
        })
        .to_string()
    }

    #[test]
    fn a_sign_in_round_trips_to_the_same_text() {
        let text = json!({
            "ide": {"token": ide_token("aoa-1", "aor-1", "2026-12-16T05:00:00Z"),
                    "connection": {"authMethod": "IdC"}},
            "cli": {"kirocli:social:token": cli_row("aoa-cli")},
        })
        .to_string();
        let parsed = SignIn::parse(&Secret::new(&text)).unwrap();
        let again = SignIn::parse(&parsed.to_secret()).unwrap();
        assert_eq!(parsed, again);
        assert_eq!(parsed.to_secret(), again.to_secret());
        let bearer = parsed.bearer().unwrap();
        assert_eq!(bearer.access, "aoa-1", "the IDE's token first");
        assert_eq!(bearer.expires_at, seconds("2026-12-16T05:00:00Z"));
    }

    #[test]
    fn a_cli_only_sign_in_uses_kiro_clis_token() {
        let text = json!({"cli": {"kirocli:social:token": cli_row("aoa-cli")}}).to_string();
        let s = SignIn::parse(&Secret::new(text)).unwrap();
        assert!(s.ide.is_none());
        assert_eq!(s.bearer().unwrap().access, "aoa-cli");
    }

    #[test]
    fn text_haryx_cannot_switch_to_is_refused() {
        for bad in [
            "not json".to_owned(),
            json!({}).to_string(),
            json!({"ide": {"token": {"accessToken": "a"}}}).to_string(),
            json!({"cli": {"kirocli:social:token": "{}"}}).to_string(),
            json!({"cli": {"other:key": cli_row("a")}}).to_string(),
            json!({"ide": "x"}).to_string(),
        ] {
            assert!(SignIn::parse(&Secret::new(&bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_a_hex_client_id_hash_names_a_file() {
        let token = |h: &str| json!({"clientIdHash": h}).as_object().unwrap().clone();
        let good = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(client_id_hash(&token(good)), Some(good));
        assert_eq!(client_id_hash(&token("../../../etc/passwd")), None);
        assert_eq!(client_id_hash(&token("abc")), None);
    }
}
