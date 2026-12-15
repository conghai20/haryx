//! Grok Build (`grok`): `$GROK_HOME/auth.json` (default `~/.grok/auth.json`; `GROK_AUTH_PATH`
//! moves only the file), always read and written under Grok's own exclusive lock on
//! `auth.json.lock` beside it, at 0600.
//!
//! The file is a map keyed by scope. HaryX's live sign-in is one of two entries: the OAuth entry
//! (`https://auth.x.ai::<client id>`) or, when there is none, the API key entry (`xai::api_key`).
//! Grok serves the OAuth session as the login when both exist, so:
//! - installing an OAuth sign-in replaces only the OAuth entry;
//! - installing an API key replaces the API key entry and drops the OAuth entry (it was the live
//!   one, already captured back into its slot), or Grok would keep using it;
//! - clearing removes the live entry only.
//!
//! Every other entry (other scopes, legacy entries) is kept as it is. A sign-in moved by HaryX is
//! one entry's JSON, unknown fields included.
//!
//! Usage comes from Grok's billing endpoint ([`billing`]); parked OAuth sign-ins are refreshed
//! through [`token`] (Grok rotates refresh tokens; see [`super::refresh`]).

mod billing;
mod proxy;
mod token;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::live::LiveStore;
use super::live::file::LiveFile;
use super::refresh::RefreshError;
use super::tool::{Credential, Identity, Secret, SignIn, Tool, Usage};
use crate::error::{Error, Result};
use crate::paths::PathEnv;
use crate::provider::Provider;

/// Grok Build's OAuth client id (grok-build `xai-grok-login/src/config.rs`).
pub const CLIENT_ID: &str = "b1a00492-073a-47ea-816f-4c329264a828";
/// The auth.json scope of an OAuth sign-in: `<issuer>::<client id>`.
pub const OAUTH_SCOPE: &str = "https://auth.x.ai::b1a00492-073a-47ea-816f-4c329264a828";
/// The auth.json scope of an API key (`grok login --api-key`).
pub const API_KEY_SCOPE: &str = "xai::api_key";
/// Grok's lock file, beside `auth.json` (grok-build `manager/lock.rs`).
pub const LOCK_FILE: &str = "auth.json.lock";
const VERSION_TIMEOUT: Duration = Duration::from_secs(20);

/// Where the requests go. Grok's own defaults; tests point them at a stub.
#[derive(Clone, Debug)]
pub struct Endpoints {
    /// The cli-chat-proxy base, ending in `/v1`.
    pub proxy: String,
    /// The OAuth token endpoint.
    pub token: String,
}

impl Endpoints {
    pub fn grok() -> Self {
        Endpoints {
            proxy: billing::PROXY_BASE.into(),
            token: token::TOKEN_URL.into(),
        }
    }

    /// Grok's defaults, with the proxy moved as Grok moves it (`GROK_CLI_CHAT_PROXY_BASE_URL`,
    /// then `GROK_PROXY_URL`) when the override is safe to send tokens to ([`proxy::check`]).
    /// The second value is the warning for a refused override.
    fn from_env() -> (Self, Option<String>) {
        let values = proxy::VARS.map(|k| (k, std::env::var(k).ok()));
        let vars: Vec<(&str, Option<&str>)> =
            values.iter().map(|(k, v)| (*k, v.as_deref())).collect();
        let (proxy, warning) = proxy::pick(&vars);
        let endpoints = Endpoints {
            proxy,
            ..Endpoints::grok()
        };
        (endpoints, warning)
    }
}

/// The Grok adapter.
pub struct GrokTool {
    live: LiveFile,
    endpoints: Endpoints,
    /// `grok --version`, asked once per process.
    version: OnceLock<Option<String>>,
    /// Shown by `list` and `doctor`: a refused proxy override.
    warnings: Vec<String>,
}

/// The Grok adapter for this machine.
pub fn tool(env: &PathEnv) -> Result<Box<dyn Tool>> {
    let non_empty = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let home = non_empty("GROK_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home.join(".grok"));
    let auth = non_empty("GROK_AUTH_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("auth.json"));
    let (endpoints, warning) = Endpoints::from_env();
    Ok(Box::new(
        GrokTool::at(&auth, endpoints).with_warnings(warning),
    ))
}

impl GrokTool {
    /// The adapter for the auth file at `auth`, locked by `auth.json.lock` beside it.
    pub fn at(auth: &Path, endpoints: Endpoints) -> Self {
        GrokTool {
            live: LiveFile::new(auth).locked_by(auth.with_file_name(LOCK_FILE)),
            endpoints,
            version: OnceLock::new(),
            warnings: Vec::new(),
        }
    }

    fn with_warnings(self, warning: Option<String>) -> Self {
        GrokTool {
            warnings: warning.into_iter().collect(),
            ..self
        }
    }

    #[cfg(test)]
    fn with_version(self, version: Option<&str>) -> Self {
        let _ = self.version.set(version.map(str::to_owned));
        self
    }

    #[cfg(test)]
    fn with_lock_timeout(self, timeout: Duration) -> Self {
        GrokTool {
            live: self.live.with_lock_timeout(timeout),
            ..self
        }
    }

    fn client_version(&self) -> Option<&str> {
        self.version.get_or_init(grok_version).as_deref()
    }
}

/// The installed `grok --version`, when it answers.
fn grok_version() -> Option<String> {
    let bin = crate::spawn::resolve(
        std::ffi::OsStr::new("grok"),
        std::env::var_os("PATH").as_deref(),
    )?;
    let opts = crate::spawn::RunOptions {
        env: vec![("NO_COLOR".into(), "1".into())],
        timeout: Some(VERSION_TIMEOUT),
        ..Default::default()
    };
    let out = crate::spawn::run(&[bin.as_os_str(), "--version".as_ref()], &opts).ok()?;
    crate::provider::gemini::home::parse_version(&out.stdout)
}

/// One auth.json entry, as moved by HaryX.
pub(super) fn entry(secret: &Secret) -> Result<Map<String, Value>> {
    let Ok(Value::Object(map)) = serde_json::from_str(secret.expose()) else {
        return Err(Error::Validation("not a Grok sign-in".into()));
    };
    if text(&map, "key").is_none() {
        return Err(Error::Validation("a Grok sign-in without a key".into()));
    }
    Ok(map)
}

/// A non-empty string field.
pub(super) fn text<'a>(map: &'a Map<String, Value>, field: &str) -> Option<&'a str> {
    map.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn is_api_key(map: &Map<String, Value>) -> bool {
    text(map, "auth_mode") == Some("api_key")
}

/// The scope map in `auth.json`. A file that is not a JSON object is never overwritten.
fn scopes(text: Option<&str>) -> Result<Map<String, Value>> {
    match text.map(serde_json::from_str::<Value>) {
        None => Ok(Map::new()),
        Some(Ok(Value::Object(map))) => Ok(map),
        Some(_) => Err(Error::Config(
            "Grok's auth.json is damaged; HaryX leaves it alone (run `grok login`)".into(),
        )),
    }
}

fn render(map: &Map<String, Value>) -> Result<Option<String>> {
    if map.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string_pretty(map)? + "\n"))
}

/// The live entry: OAuth first, else the API key.
fn live_entry(map: &Map<String, Value>) -> Option<&Value> {
    map.get(OAUTH_SCOPE)
        .filter(|v| v.is_object())
        .or_else(|| map.get(API_KEY_SCOPE).filter(|v| v.is_object()))
}

fn short_hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn now_rfc3339() -> String {
    jiff::Timestamp::now().to_string()
}

impl Tool for GrokTool {
    fn provider(&self) -> Provider {
        Provider::Grok
    }

    fn read_live(&self) -> Result<Option<Secret>> {
        let text = self.live.read()?;
        let map = scopes(text.as_deref())?;
        Ok(live_entry(&map)
            .map(|v| Secret::new(v.to_string()))
            .filter(|s| entry(s).is_ok()))
    }

    fn write_live(&self, secret: &Secret) -> Result<()> {
        let new = entry(secret)?;
        self.live.update(|current| {
            let mut map = scopes(current)?;
            if is_api_key(&new) {
                map.remove(OAUTH_SCOPE);
                map.insert(API_KEY_SCOPE.into(), Value::Object(new));
            } else {
                map.insert(OAUTH_SCOPE.into(), Value::Object(new));
            }
            render(&map)
        })
    }

    fn clear_live(&self) -> Result<()> {
        self.live.update(|current| {
            let mut map = scopes(current)?;
            if map.remove(OAUTH_SCOPE).is_none() {
                map.remove(API_KEY_SCOPE);
            }
            render(&map)
        })
    }

    fn forget_previous(&self) -> Result<()> {
        self.live.forget_previous()
    }

    fn identity(&self, secret: &Secret) -> Result<Identity> {
        let map = entry(secret)?;
        let key = text(&map, "key").unwrap_or_default();
        if is_api_key(&map) {
            return Ok(Identity {
                key: format!("api_key:{}", short_hash(key)),
                email: None,
                plan: None,
                credential: Credential::ApiKey,
                key_hint: Some(Secret::new(key).hint()),
            });
        }
        let user = text(&map, "user_id")
            .ok_or_else(|| Error::Validation("a Grok sign-in without a user id".into()))?;
        Ok(Identity {
            key: user.to_owned(),
            email: Some(text(&map, "email").unwrap_or(user).to_owned()),
            plan: None,
            credential: Credential::Oauth,
            key_hint: None,
        })
    }

    fn cli_processes(&self) -> &'static [&'static str] {
        &["grok"]
    }

    fn follows(&self) -> &'static [&'static str] {
        &["cli"]
    }

    fn sign_in(&self) -> SignIn {
        SignIn::Command(vec!["grok".into(), "login".into()])
    }

    fn api_key(&self, key: &str) -> Result<Option<Secret>> {
        let key = key.trim();
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            return Err(Error::Validation("that is not a Grok API key".into()));
        }
        // The shape `grok login --api-key` writes (grok-build `storage.rs`, `store_api_key`).
        let entry = serde_json::json!({
            "key": key,
            "auth_mode": "api_key",
            "create_time": now_rfc3339(),
            "user_id": "",
            "email": null,
        });
        Ok(Some(Secret::new(entry.to_string())))
    }

    fn usage(&self, secret: &Secret) -> Result<Option<Usage>> {
        let map = entry(secret)?;
        if is_api_key(&map) {
            // API keys are billed on the xAI console; Grok's credits endpoint is for sign-ins.
            return Ok(None);
        }
        let now = jiff::Timestamp::now().as_second();
        billing::read(&self.endpoints.proxy, &map, self.client_version(), now).map(Some)
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }

    fn needs_refresh(&self, secret: &Secret, now: i64) -> bool {
        entry(secret).is_ok_and(|map| token::needs_refresh(&map, now))
    }

    fn refresh(&self, secret: &Secret, now: i64) -> std::result::Result<Secret, RefreshError> {
        let map = entry(secret).map_err(|e| RefreshError::Spent(e.to_string()))?;
        token::refresh(&self.endpoints.token, map, now)
            .map(|m| Secret::new(Value::Object(m).to_string()))
    }

    fn rotates(&self, secret: &Secret) -> bool {
        entry(secret).is_ok_and(|map| token::rotates(&map))
    }

    fn expires_at(&self, secret: &Secret) -> Option<i64> {
        entry(secret).ok().and_then(|map| token::expires_at(&map))
    }
}

#[cfg(test)]
mod tests;
