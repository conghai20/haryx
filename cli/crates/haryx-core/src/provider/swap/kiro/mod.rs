//! Kiro: the IDE's sign-in files in `~/.aws/sso/cache` and kiro-cli's `auth_kv` rows, switched
//! together as one account (plan: `docs/new-providers-plan.md`, wave 2).
//!
//! Facts (Kiro 1.7.43 and kiro-cli 3.11.0, their bundles read for facts only):
//! - The IDE keeps `kiro-auth-token.json`, plus `kiro-connection.json` and, for IAM Identity
//!   Center / Builder ID, the client registration `<clientIdHash>.json`, all under
//!   `<home>/.aws/sso/cache`. Every other file there belongs to the AWS CLI and is never touched.
//! - kiro-cli keeps its own sign-in (since 2.16 it no longer shares the IDE's file) in
//!   `data.sqlite3`, table `auth_kv`, under its data folder (`~/Library/Application Support/
//!   kiro-cli`, `$XDG_DATA_HOME/kiro-cli`; on Windows `%LOCALAPPDATA%\kiro-cli`, not yet seen on a
//!   real install). A missing database means kiro-cli is not installed here.
//! - Tokens are opaque and expire within an hour; refresh tokens rotate, so a refresh runs only
//!   under the refresh lease ([`super::refresh`]) and is sealed before use.
//! - The IDE refreshes its sign-in only while it runs. When it is closed and the live access
//!   token has expired, [`Tool::read_live`] refreshes it and writes it back, as Kiro would on its
//!   next start: otherwise HaryX could not ask Kiro whose it is, and a switch would set aside a
//!   sign-in whose refresh token is the only live one.
//! - `KIRO_API_KEY` wins over any saved sign-in in the IDE (`list` and `doctor` say so).

mod api;
mod signin;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

pub use api::{KiroApi, SystemKiro, Who};
use signin::{Bearer, Ide, SignIn, client_id_hash, is_ide_token, is_registration, text};

use super::app::{AppControl, SystemApps};
use super::live::LiveStore;
use super::live::file::LiveFile;
use super::live::sqlite_rows::LiveSqliteRows;
use super::refresh::RefreshError;
use super::tool::{AppInfo, Credential, Identity, Secret, Tool, Usage};
use crate::error::{Error, Result};
use crate::paths::{HostOs, PathEnv};
use crate::provider::Provider;

const TOKEN_FILE: &str = "kiro-auth-token.json";
const CONNECTION_FILE: &str = "kiro-connection.json";
/// HaryX's own lock around a refresh of the live token file (Kiro takes none of its own), so two
/// HaryX runs never spend the same refresh token.
const REFRESH_LOCK: &str = "kiro-auth-token.json.haryx-lock";
const CLI_TABLE: &str = "auth_kv";
/// A sign-in whose access token expires within this long is refreshed before use.
const MARGIN_S: i64 = 300;

/// The Kiro IDE. macOS runs `Kiro` inside `Kiro.app`, Windows `Kiro.exe`, Linux `kiro`; the
/// installers put a `kiro` command on `PATH` for the reopen.
const KIRO_APP: AppInfo = AppInfo {
    name: "Kiro",
    processes: &["kiro"],
    mac_bundle: Some("dev.kiro.desktop"),
    launch: &["kiro"],
};

/// The Kiro adapter.
pub struct KiroTool {
    cache_dir: PathBuf,
    token: LiveFile,
    connection: LiveFile,
    cli: LiveSqliteRows,
    api: Arc<dyn KiroApi>,
    apps: Arc<dyn AppControl>,
    /// Who each access token is, asked once per process (keyed by a hash, never the token).
    known: Mutex<HashMap<String, Who>>,
    warnings: Vec<String>,
}

/// The Kiro adapter for this machine.
pub fn tool(env: &PathEnv) -> Result<Box<dyn Tool>> {
    let api_key_set = std::env::var_os("KIRO_API_KEY").is_some_and(|v| !v.is_empty());
    let warnings = api_key_set
        .then(|| {
            "KIRO_API_KEY is set: Kiro uses that key instead of the saved sign-in, so a switch \
             changes nothing in the IDE until it is unset"
                .to_owned()
        })
        .into_iter()
        .collect();
    Ok(Box::new(KiroTool {
        warnings,
        ..KiroTool::at(
            &env.home.join(".aws").join("sso").join("cache"),
            &cli_database(env),
            Arc::new(SystemKiro),
            Arc::new(SystemApps),
        )
    }))
}

/// kiro-cli's database on this machine.
fn cli_database(env: &PathEnv) -> PathBuf {
    let data = match env.os {
        HostOs::MacOs => env.home.join("Library").join("Application Support"),
        HostOs::Windows => env
            .local_app_data
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| env.home.join("AppData").join("Local")),
        _ => env
            .xdg_data_home
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| env.home.join(".local").join("share")),
    };
    data.join("kiro-cli").join("data.sqlite3")
}

fn hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest[..12].iter().map(|b| format!("{b:02x}")).collect()
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// A JSON object file. A file that is there but is not one is never overwritten.
fn object_file(text: Option<String>, name: &str) -> Result<Option<Map<String, Value>>> {
    match text.as_deref().map(serde_json::from_str::<Value>) {
        None => Ok(None),
        Some(Ok(Value::Object(map))) => Ok(Some(map)),
        Some(_) => Err(Error::Config(format!(
            "Kiro's {name} is damaged; HaryX leaves it alone (sign in again in Kiro)"
        ))),
    }
}

fn render(map: &Map<String, Value>) -> Result<String> {
    Ok(serde_json::to_string_pretty(map)? + "\n")
}

impl KiroTool {
    /// The adapter for the IDE files in `cache_dir` and kiro-cli's database at `cli_db`.
    pub fn at(
        cache_dir: &Path,
        cli_db: &Path,
        api: Arc<dyn KiroApi>,
        apps: Arc<dyn AppControl>,
    ) -> Self {
        KiroTool {
            cache_dir: cache_dir.to_path_buf(),
            token: LiveFile::new(cache_dir.join(TOKEN_FILE))
                .locked_by(cache_dir.join(REFRESH_LOCK)),
            connection: LiveFile::new(cache_dir.join(CONNECTION_FILE)),
            cli: LiveSqliteRows::new(cli_db, CLI_TABLE, signin::CLI_KEYS),
            api,
            apps,
            known: Mutex::new(HashMap::new()),
            warnings: Vec::new(),
        }
    }

    fn registration_file(&self, hash: &str) -> LiveFile {
        LiveFile::new(self.cache_dir.join(format!("{hash}.json")))
    }

    /// The IDE side as it is now.
    fn read_ide(&self) -> Result<Option<Ide>> {
        let Some(token) = object_file(self.token.read()?, TOKEN_FILE)? else {
            return Ok(None);
        };
        if !is_ide_token(&token) {
            return Ok(None);
        }
        let connection = object_file(self.connection.read()?, CONNECTION_FILE)?;
        let registration = match client_id_hash(&token) {
            Some(h) => object_file(self.registration_file(h).read()?, "client registration")?
                .filter(is_registration),
            None => None,
        };
        Ok(Some(Ide {
            token,
            connection,
            registration,
        }))
    }

    fn read_cli(&self) -> Result<Option<Map<String, Value>>> {
        let Some(text) = self.cli.read()? else {
            return Ok(None);
        };
        let Ok(Value::Object(rows)) = serde_json::from_str::<Value>(&text) else {
            return Ok(None);
        };
        Ok(signin::cli_token(&rows).is_some().then_some(rows))
    }

    fn write_ide(&self, ide: Option<&Ide>) -> Result<()> {
        let Some(ide) = ide else {
            self.connection.clear()?;
            return self.token.clear();
        };
        if let (Some(h), Some(reg)) = (client_id_hash(&ide.token), &ide.registration) {
            let file = self.registration_file(h);
            // Never over another tool's file that happens to have this name.
            let existing = object_file(file.read()?, "client registration")?;
            if existing.is_some_and(|e| !is_registration(&e)) || !is_registration(reg) {
                return Err(Error::CredentialWrite(format!(
                    "{} is not a Kiro client registration; HaryX left it alone",
                    file.path().display()
                )));
            }
            file.write(&render(reg)?)?;
            // The same client's registration either way: no copy of its secret is kept.
            file.forget_previous()?;
        }
        match &ide.connection {
            Some(c) => self.connection.write(&render(c)?)?,
            None => self.connection.clear()?,
        }
        // Last: Kiro watches this file, and reads the others when it changes.
        self.token.write(&render(&ide.token)?)
    }

    fn write_cli(&self, rows: Option<&Map<String, Value>>) -> Result<()> {
        match rows {
            // kiro-cli is not installed here: its part of the account waits in the slot.
            Some(_) if !self.cli.path().is_file() => Ok(()),
            Some(rows) => self.cli.write(&Value::Object(rows.clone()).to_string()),
            None => self.cli.clear(),
        }
    }

    /// Who `bearer` is, asking Kiro once per access token.
    fn who(&self, bearer: &Bearer) -> Result<Who> {
        let key = hash(&bearer.access);
        if let Some(w) = self.known.lock().ok().and_then(|k| k.get(&key).cloned()) {
            return Ok(w);
        }
        let (region, arn) = target(bearer)?;
        let body = self.api.usage_limits(region, &bearer.access, arn)?;
        let who = api::who(&body)?;
        if let Ok(mut known) = self.known.lock() {
            known.insert(key, who.clone());
        }
        Ok(who)
    }

    /// When the IDE is closed and its live access token has expired, refresh it and write it
    /// back under HaryX's lock (see the module docs). Any failure leaves the file as it was.
    fn revive_closed_ide(&self) {
        let expired = |t: &Map<String, Value>| {
            text(t, "expiresAt")
                .and_then(signin::seconds)
                .is_some_and(|at| at - now() <= MARGIN_S)
        };
        let Ok(Some(ide)) = self.read_ide() else {
            return;
        };
        if !expired(&ide.token) || !self.apps.pids(KIRO_APP.processes).is_empty() {
            return;
        }
        let result = self.token.update(|current| {
            let Some(token) = object_file(current.map(str::to_owned), TOKEN_FILE)? else {
                return Ok(current.map(str::to_owned));
            };
            if !expired(&token) {
                return Ok(current.map(str::to_owned));
            }
            let ide = Ide { token, ..ide };
            let fresh = refresh_ide(self.api.as_ref(), &ide, now())
                .map_err(|e| Error::Credential(e.to_string()))?;
            // Kiro takes no lock: if it started and wrote its own refresh meanwhile, its file wins.
            let on_disk = std::fs::read_to_string(self.token.path()).ok();
            if on_disk.as_deref().map(str::trim) != current.map(str::trim) {
                return Err(Error::Credential("Kiro wrote its sign-in meanwhile".into()));
            }
            render(&fresh.token).map(Some)
        });
        if let Err(e) = result {
            log::debug!("could not refresh Kiro's closed sign-in: {e}");
        }
    }
}

/// The region and profile a request goes to.
fn target(bearer: &Bearer) -> Result<(&str, &str)> {
    let arn = bearer
        .profile_arn
        .as_deref()
        .ok_or_else(|| Error::Credential("this Kiro sign-in names no profile".into()))?;
    let region = api::region_of(arn).ok_or_else(|| {
        Error::Credential("this Kiro sign-in's profile is not one HaryX reads".into())
    })?;
    Ok((region, arn))
}

/// An RFC 3339 time `secs` from `now`.
fn expires_in(now: i64, secs: Option<i64>) -> Option<String> {
    jiff::Timestamp::from_second(now.checked_add(secs?)?)
        .ok()
        .map(|t| t.to_string())
}

/// The IDE side refreshed: social through Kiro's auth service, IdC through AWS SSO-OIDC.
fn refresh_ide(api: &dyn KiroApi, ide: &Ide, now: i64) -> std::result::Result<Ide, RefreshError> {
    let t = &ide.token;
    let refresh_token = text(t, "refreshToken")
        .ok_or_else(|| RefreshError::Spent("this Kiro sign-in has no refresh token".into()))?;
    let answer = if text(t, "authMethod") == Some("IdC") {
        let region = text(t, "region")
            .filter(|r| api::is_region(r))
            .ok_or_else(|| RefreshError::Spent("this Kiro sign-in names no region".into()))?;
        let reg = ide.registration.as_ref();
        let field = |k| reg.and_then(|r| text(r, k));
        let (Some(id), Some(secret)) = (field("clientId"), field("clientSecret")) else {
            return Err(RefreshError::Spent(
                "this Kiro sign-in's client registration is missing; sign in again".into(),
            ));
        };
        let url = format!("https://oidc.{region}.amazonaws.com/token");
        api.refresh(&url, &api::idc_body(id, secret, refresh_token))?
    } else {
        let body = serde_json::json!({ "refreshToken": refresh_token });
        api.refresh(api::SOCIAL_REFRESH_URL, &body)?
    };
    let field = |k: &str| {
        answer
            .get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let access = field("accessToken")
        .ok_or_else(|| RefreshError::Transient("Kiro's refresh answer has no token".into()))?;
    let mut token = t.clone();
    token.insert("accessToken".into(), access.into());
    if let Some(rt) = field("refreshToken") {
        token.insert("refreshToken".into(), rt.into());
    }
    if let Some(arn) = field("profileArn") {
        token.insert("profileArn".into(), arn.into());
    }
    let secs = answer.get("expiresIn").and_then(Value::as_i64);
    if let Some(at) = expires_in(now, secs) {
        token.insert("expiresAt".into(), at.into());
    }
    Ok(Ide {
        token,
        ..ide.clone()
    })
}

impl Tool for KiroTool {
    fn provider(&self) -> Provider {
        Provider::Kiro
    }

    fn read_live(&self) -> Result<Option<Secret>> {
        let sign_in = SignIn {
            ide: self.read_ide()?,
            cli: self.read_cli()?,
        };
        Ok((sign_in.ide.is_some() || sign_in.cli.is_some()).then(|| sign_in.to_secret()))
    }

    fn write_live(&self, secret: &Secret) -> Result<()> {
        let sign_in = SignIn::parse(secret)?;
        self.write_cli(sign_in.cli.as_ref())?;
        self.write_ide(sign_in.ide.as_ref())
    }

    fn clear_live(&self) -> Result<()> {
        self.cli.clear()?;
        self.write_ide(None)
    }

    fn before_capture(&self) {
        self.revive_closed_ide();
    }

    fn forget_previous(&self) -> Result<()> {
        self.token.forget_previous()?;
        self.connection.forget_previous()?;
        self.cli.forget_previous()
    }

    fn identity(&self, secret: &Secret) -> Result<Identity> {
        let bearer = SignIn::parse(secret)?
            .bearer()
            .ok_or_else(|| Error::Validation("a Kiro sign-in without a token".into()))?;
        let who = self.who(&bearer)?;
        Ok(Identity {
            email: Some(who.email.clone().unwrap_or_else(|| who.user_id.clone())),
            key: who.user_id,
            plan: who.plan,
            credential: Credential::Oauth,
            key_hint: None,
        })
    }

    fn app(&self) -> Option<AppInfo> {
        Some(KIRO_APP)
    }

    fn cli_processes(&self) -> &'static [&'static str] {
        &["kiro-cli", "kiro-cli-chat"]
    }

    fn follows(&self) -> &'static [&'static str] {
        &["app", "cli"]
    }

    fn sign_in(&self) -> super::tool::SignIn {
        super::tool::SignIn::OpenApp
    }

    fn usage(&self, secret: &Secret) -> Result<Option<Usage>> {
        let bearer = SignIn::parse(secret)?
            .bearer()
            .ok_or_else(|| Error::Validation("a Kiro sign-in without a token".into()))?;
        let (region, arn) = target(&bearer)?;
        let body = self.api.usage_limits(region, &bearer.access, arn)?;
        if let (Ok(who), Ok(mut known)) = (api::who(&body), self.known.lock()) {
            known.insert(hash(&bearer.access), who);
        }
        Ok(Some(api::parse_usage(&body, now())))
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }

    fn needs_refresh(&self, secret: &Secret, now: i64) -> bool {
        SignIn::parse(secret).is_ok_and(|s| {
            s.ide.is_some()
                && s.bearer()
                    .and_then(|b| b.expires_at)
                    .is_some_and(|at| at - now <= MARGIN_S)
        })
    }

    /// Refreshes the IDE side, which usage and identity read. kiro-cli refreshes its own side
    /// when it runs on the account.
    fn refresh(&self, secret: &Secret, now: i64) -> std::result::Result<Secret, RefreshError> {
        let sign_in = SignIn::parse(secret).map_err(|e| RefreshError::Spent(e.to_string()))?;
        let Some(ide) = &sign_in.ide else {
            return Err(RefreshError::Transient(
                "kiro-cli refreshes this sign-in when it runs on the account".into(),
            ));
        };
        let ide = refresh_ide(self.api.as_ref(), ide, now)?;
        Ok(SignIn {
            ide: Some(ide),
            ..sign_in
        }
        .to_secret())
    }

    fn rotates(&self, secret: &Secret) -> bool {
        SignIn::parse(secret).is_ok_and(|s| s.bearer().is_some_and(|b| b.refreshable))
    }

    fn expires_at(&self, secret: &Secret) -> Option<i64> {
        SignIn::parse(secret).ok()?.bearer()?.expires_at
    }
}

#[cfg(test)]
mod tests;
