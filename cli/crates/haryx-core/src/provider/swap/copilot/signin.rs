//! A Copilot sign-in as HaryX moves it, and the `config.json` keys that belong to it.
//!
//! The secret text is `{"keychain"?: {account, password}, "config": {…}}`:
//! - `keychain`: the `copilot-cli` keychain item, filed under whatever account name Copilot gave
//!   it (`host:login`), absent when Copilot keeps its token in plain text;
//! - `config`: the sign-in keys of `$COPILOT_HOME/config.json` (`loggedInUsers`, the last-used
//!   user, and the plaintext token when there is no keychain).
//!
//! The docs name `loggedInUsers` but neither the last-used key nor the plaintext token's key, so
//! sign-in keys are found by what they are: each top-level key whose name contains `loggedin`
//! (any case, separators ignored) or whose value holds a GitHub token. They move together,
//! verbatim; every other key of the file is kept. The file is read as JSONC; a write is plain
//! JSON, so comments in it do not survive a write.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::agents::jsonc;
use crate::error::{Error, Result};
use crate::provider::swap::live::keychain::KeychainEntry;

/// GitHub token prefixes Copilot accepts: OAuth tokens (Copilot CLI's own `gho_`, GitHub App
/// `ghu_`) and fine-grained personal access tokens.
const TOKEN_PREFIXES: [&str; 3] = ["gho_", "ghu_", "github_pat_"];

pub(super) type Config = Map<String, Value>;

fn is_token(text: &str) -> bool {
    TOKEN_PREFIXES.iter().any(|p| text.starts_with(p))
}

fn holds_token(value: &Value) -> bool {
    match value {
        Value::String(s) => is_token(s),
        Value::Array(items) => items.iter().any(holds_token),
        Value::Object(map) => map.values().any(holds_token),
        _ => false,
    }
}

fn plain_name(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

fn is_sign_in_key(name: &str, value: &Value) -> bool {
    plain_name(name).contains("loggedin") || holds_token(value)
}

fn not_copilot() -> Error {
    Error::Validation("not a GitHub Copilot sign-in HaryX saved".into())
}

/// One sign-in, as the live store keeps it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SignIn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keychain: Option<KeychainEntry>,
    #[serde(default)]
    pub config: Config,
}

impl SignIn {
    /// A sign-in that holds a token, or an error for any other text.
    pub fn parse(text: &str) -> Result<SignIn> {
        let sign_in: SignIn = serde_json::from_str(text).map_err(|_| not_copilot())?;
        match sign_in.token() {
            Some(_) => Ok(sign_in),
            None => Err(not_copilot()),
        }
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The token, with the account name it is filed under (the keychain account, or the key
    /// that holds it in `config.json`) when there is one.
    pub fn token(&self) -> Option<(Option<&str>, &str)> {
        match &self.keychain {
            Some(e) if !e.password.trim().is_empty() => {
                Some((Some(e.account.as_str()), e.password.trim()))
            }
            Some(_) => None,
            None => self.config.values().find_map(|v| find_token(None, v)),
        }
    }
}

/// The first token in `value`, with the object key it sits under (`{"<host>:<login>": token}`).
fn find_token<'a>(key: Option<&'a str>, value: &'a Value) -> Option<(Option<&'a str>, &'a str)> {
    match value {
        Value::String(s) if is_token(s) => Some((key, s.as_str())),
        Value::Array(items) => items.iter().find_map(|v| find_token(None, v)),
        Value::Object(map) => map.iter().find_map(|(k, v)| find_token(Some(k), v)),
        _ => None,
    }
}

/// `config.json`'s text as an object; absent or empty text is an empty object.
pub(super) fn parse_config(text: Option<&str>) -> Result<Config> {
    let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
        return Ok(Config::new());
    };
    match jsonc::parse(text) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(Error::Config(
            "Copilot's config.json is not a JSON object HaryX can edit".into(),
        )),
    }
}

/// The sign-in keys of `config`.
pub(super) fn sign_in_keys(config: &Config) -> Config {
    config
        .iter()
        .filter(|(k, v)| is_sign_in_key(k, v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Whether `keys` hold a plaintext token.
pub(super) fn has_token(keys: &Config) -> bool {
    keys.values().any(holds_token)
}

/// `config` with its sign-in keys replaced by `keys`, every other key kept in its place.
pub(super) fn with_sign_in(config: &Config, keys: &Config) -> Config {
    config
        .iter()
        .filter(|(k, v)| !is_sign_in_key(k, v))
        .chain(keys.iter())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// How many accounts `config.json` lists as signed in (`loggedInUsers`, an array or an object).
pub(super) fn logged_in_count(config: &Config) -> usize {
    config
        .iter()
        .filter(|(k, _)| plain_name(k) == "loggedinusers")
        .map(|(_, v)| match v {
            Value::Array(items) => items.len(),
            Value::Object(map) => map.len(),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}
