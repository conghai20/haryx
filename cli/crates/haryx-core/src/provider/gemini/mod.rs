//! Gemini CLI accounts: API keys and Vertex AI projects (plan: `docs/gemini-plan.md`).
//!
//! Google moved personal sign-ins to Antigravity CLI on 2026-06-18, so a Gemini CLI account here is
//! a key or a Vertex project, never a Google login. HaryX never touches Gemini CLI's OAuth files.
//!
//! Layout under the store root, `providers/gemini/`:
//! - `accounts.json`: the registry (no secrets);
//! - the secrets, through the same [`CredentialStore`] as Claude's slot backups (Keychain service
//!   [`SECRET_SERVICE`] on macOS, sealed `.enc` files under `credentials/` elsewhere);
//! - `homes/<num>/.gemini/`: each account's own Gemini CLI home for `run` (see [`home`]);
//! - `switches.log`: `<unix seconds> <num>` per switch, to attribute default-home sessions.

pub mod files;
pub mod home;
pub mod install;
pub mod reach;
pub mod usage;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::credentials::{CredentialStore, KeychainBackend, StoreHost, Tunables};
use crate::fsutil::{self, WriteOptions};
use crate::keychain::{self, Security};
use crate::locking::FileLock;
use crate::paths::{self, PathEnv};
use crate::{Error, Result};

/// Keychain service of the stored keys (macOS).
pub const SECRET_SERVICE: &str = "haryx-gemini";
/// The second half of each secret's name, after the account number.
const SECRET_LABEL: &str = "gemini";
/// Oldest Gemini CLI with `GEMINI_CLI_HOME`, which `run` needs.
pub const MIN_VERSION: &str = "0.25.0";
/// How Gemini CLI is installed when neither npm nor Homebrew is found to say more ([`install`]).
pub const INSTALL_HINT: &str = "npm install -g @google/gemini-cli";
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// What an account authenticates with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A Gemini API key (`GEMINI_API_KEY`).
    ApiKey,
    /// A Vertex AI project: Application Default Credentials, or an express-mode key.
    Vertex,
}

impl Kind {
    /// Gemini CLI's `security.auth.selectedType` for this kind.
    pub fn auth_type(self) -> &'static str {
        match self {
            Kind::ApiKey => "gemini-api-key",
            Kind::Vertex => "vertex-ai",
        }
    }

    /// The JSON name (`api_key`, `vertex`).
    pub fn name(self) -> &'static str {
        match self {
            Kind::ApiKey => "api_key",
            Kind::Vertex => "vertex",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vertex {
    pub project: String,
    pub location: String,
}

/// One account, as stored and as listed. Never holds the secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub num: i64,
    pub alias: Option<String>,
    pub credential: Kind,
    /// The key's last four characters, to tell keys apart.
    pub key_hint: Option<String>,
    pub vertex: Option<Vertex>,
    pub added_at: i64,
}

impl Account {
    /// `#2 (work)`, for messages.
    pub fn display(&self) -> String {
        match &self.alias {
            Some(alias) => format!("#{} ({alias})", self.num),
            None => format!("#{}", self.num),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    #[serde(default)]
    active: Option<i64>,
    #[serde(default)]
    accounts: Vec<Account>,
}

/// What a new account is made of.
#[derive(Clone, Debug)]
pub enum NewAccount {
    ApiKey { key: String },
    Vertex { vertex: Vertex, key: Option<String> },
}

/// The Gemini accounts on this machine.
pub struct GeminiStore {
    root: PathBuf,
    /// The home Gemini CLI uses outside HaryX (`GEMINI_CLI_HOME` or the user's home).
    default_home: PathBuf,
    secrets: CredentialStore,
}

impl GeminiStore {
    /// The store for a path environment. `default_home` is the parent of the `.gemini` that a
    /// plain `gemini` reads.
    pub fn new(
        env: &PathEnv,
        default_home: PathBuf,
        keychain: Arc<dyn KeychainBackend>,
        tunables: Tunables,
    ) -> Result<Self> {
        let store_root = paths::store_root_in(env)?;
        Ok(Self::at(&store_root, env, default_home, keychain, tunables))
    }

    /// The store under a given HaryX store root (sync passes the root it works in).
    pub fn at(
        store_root: &Path,
        env: &PathEnv,
        default_home: PathBuf,
        keychain: Arc<dyn KeychainBackend>,
        tunables: Tunables,
    ) -> Self {
        let root = store_root.join("providers").join("gemini");
        let host = StoreHost {
            platform: env.os,
            credentials_dir: root.join("credentials"),
            sequence_file: root.join("accounts.json"),
            backup_service: SECRET_SERVICE.into(),
            keychain_account: keychain::keychain_account_name(),
            env: env.clone(),
        };
        GeminiStore {
            root,
            default_home,
            secrets: CredentialStore::with_keychain(host, keychain, tunables),
        }
    }

    /// The parent of the `.gemini` a plain `gemini` reads: `GEMINI_CLI_HOME`, else `home`.
    pub fn default_home_for(home: &Path) -> PathBuf {
        std::env::var_os("GEMINI_CLI_HOME")
            .filter(|v| !v.is_empty())
            .map_or_else(|| home.to_path_buf(), PathBuf::from)
    }

    /// The store for this process, honouring `GEMINI_CLI_HOME` as Gemini CLI does.
    pub fn from_process() -> Result<Self> {
        let env = PathEnv::from_process()?;
        let default_home = Self::default_home_for(&env.home);
        Self::new(
            &env,
            default_home,
            Arc::new(Security::system()),
            Tunables::default(),
        )
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The `.gemini` directory a plain `gemini` reads.
    pub fn default_gemini_dir(&self) -> PathBuf {
        self.default_home.join(".gemini")
    }

    /// Every account, in number order, and the active one's number.
    pub fn list(&self) -> Result<(Vec<Account>, Option<i64>)> {
        let reg = self.read()?;
        Ok((reg.accounts, reg.active))
    }

    /// Add an account and store its secret. The default for plain `gemini` is left alone.
    pub fn add(&self, new: NewAccount, alias: Option<&str>, now: i64) -> Result<Account> {
        let alias = alias.map(validate_alias).transpose()?;
        let (credential, key, vertex) = match new {
            NewAccount::ApiKey { key } => (Kind::ApiKey, Some(validate_key(&key)?), None),
            NewAccount::Vertex { vertex, key } => {
                let vertex = Vertex {
                    project: validate_value("project", &vertex.project)?,
                    location: validate_value("location", &vertex.location)?,
                };
                let key = key.map(|k| validate_key(&k)).transpose()?;
                (Kind::Vertex, key, Some(vertex))
            }
        };
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        if let Some(alias) = &alias {
            ensure_alias_free(&reg, alias, None)?;
        }
        let num = reg.accounts.iter().map(|a| a.num).max().unwrap_or(0) + 1;
        let account = Account {
            num,
            alias,
            credential,
            key_hint: key.as_deref().map(key_hint),
            vertex,
            added_at: now,
        };
        if let Some(key) = &key {
            self.secrets
                .write_account_credentials(&num.to_string(), SECRET_LABEL, key)?;
        }
        reg.accounts.push(account.clone());
        self.write(&reg)?;
        Ok(account)
    }

    /// The account a number or alias (any case) names.
    pub fn resolve(&self, target: &str) -> Result<Account> {
        find(&self.read()?, target).cloned()
    }

    /// Set or clear an account's alias.
    pub fn set_alias(&self, target: &str, alias: Option<&str>) -> Result<Account> {
        let alias = alias.map(validate_alias).transpose()?;
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let num = find(&reg, target)?.num;
        if let Some(alias) = &alias {
            ensure_alias_free(&reg, alias, Some(num))?;
        }
        let account = reg
            .accounts
            .iter_mut()
            .find(|a| a.num == num)
            .expect("found above");
        account.alias = alias;
        let updated = account.clone();
        self.write(&reg)?;
        Ok(updated)
    }

    /// Remove an account: its secret, its home, and, when it was the default, HaryX's lines in
    /// the default `.env`, so the removed key stops being used.
    pub fn remove(&self, target: &str) -> Result<Account> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let account = find(&reg, target)?.clone();
        // The secret first: it is the step that can refuse, and nothing has changed yet if it does.
        self.secrets
            .delete_account_credentials_strict(&account.num.to_string(), SECRET_LABEL)?;
        if reg.active == Some(account.num) {
            self.write_default(&[], None)?;
            reg.active = None;
        }
        let home = home::account_home(&self.root, account.num);
        if home.exists() {
            std::fs::remove_dir_all(&home)?;
        }
        reg.accounts.retain(|a| a.num != account.num);
        self.write(&reg)?;
        Ok(account)
    }

    /// Make an account the one a plain `gemini` uses: HaryX's lines in the default `.env` and
    /// `selectedType` in the default `settings.json`.
    pub fn switch(&self, target: &str, now: i64) -> Result<Account> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let account = find(&reg, target)?.clone();
        let vars = self.env_vars(&account)?;
        self.write_default(&vars, Some(account.credential))?;
        reg.active = Some(account.num);
        self.write(&reg)?;
        let log = self.root.join("switches.log");
        let line = format!("{now} {}\n", account.num);
        append(&log, &line)?;
        Ok(account)
    }

    /// An account's stored key, `""` when it has none.
    pub fn stored_key(&self, account: &Account) -> Result<String> {
        // `key_hint` is set exactly when a key was stored: a Vertex project on Application Default
        // Credentials has none, and must not fail on a Keychain it never needed.
        if account.key_hint.is_none() {
            return Ok(String::new());
        }
        let (key, unreadable) =
            self.secrets
                .read_account_credentials_ex(&account.num.to_string(), SECRET_LABEL, false);
        if unreadable {
            return Err(Error::CredentialRead(format!(
                "could not read the key of Gemini account {}",
                account.display()
            )));
        }
        Ok(key)
    }

    /// The variables that sign Gemini CLI in as `account`: the key or the Vertex settings.
    pub fn env_vars(&self, account: &Account) -> Result<Vec<(String, String)>> {
        let key = self.stored_key(account)?;
        let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        match (account.credential, &account.vertex) {
            (Kind::ApiKey, _) if key.is_empty() => Err(Error::CredentialRead(format!(
                "Gemini account {} has no stored key; remove it and add it again",
                account.display()
            ))),
            (Kind::ApiKey, _) => Ok(vec![pair("GEMINI_API_KEY", &key)]),
            (Kind::Vertex, Some(v)) => {
                let mut vars = vec![
                    pair("GOOGLE_GENAI_USE_VERTEXAI", "true"),
                    pair("GOOGLE_CLOUD_PROJECT", &v.project),
                    pair("GOOGLE_CLOUD_LOCATION", &v.location),
                ];
                if !key.is_empty() {
                    vars.push(pair("GOOGLE_API_KEY", &key));
                }
                Ok(vars)
            }
            (Kind::Vertex, None) => Err(Error::Config(format!(
                "Gemini account {} is missing its Vertex project",
                account.display()
            ))),
        }
    }

    /// The account switches, oldest first: `(unix seconds, num)`.
    pub fn switches(&self) -> Vec<(i64, i64)> {
        let text = std::fs::read_to_string(self.root.join("switches.log")).unwrap_or_default();
        text.lines()
            .filter_map(|l| {
                let (at, num) = l.split_once(' ')?;
                Some((at.trim().parse().ok()?, num.trim().parse().ok()?))
            })
            .collect()
    }

    /// Rewrite HaryX's lines in the default `.env` and, with a `kind`, the auth type in the default
    /// `settings.json`. Both new texts are made before either file is written, so a file HaryX
    /// cannot edit leaves both as they were.
    fn write_default(&self, vars: &[(String, String)], kind: Option<Kind>) -> Result<()> {
        let dir = self.default_gemini_dir();
        let in_file = |path: &Path, e: Error| Error::Config(format!("{}: {e}", path.display()));
        let env_file = dir.join(".env");
        let existing = read_or_empty(&env_file)?;
        let env_text = if vars.is_empty() && existing.is_empty() {
            None
        } else {
            Some(files::with_env_block(&existing, vars).map_err(|e| in_file(&env_file, e))?)
        };
        let settings = dir.join("settings.json");
        let settings_text = match kind {
            Some(kind) => Some(
                files::with_auth_type(&read_or_empty(&settings)?, kind.auth_type())
                    .map_err(|e| in_file(&settings, e))?,
            ),
            None => None,
        };
        if env_text.is_some() || settings_text.is_some() {
            std::fs::create_dir_all(&dir)?;
        }
        if let Some(text) = env_text {
            fsutil::atomic_write_text(&env_file, &text, WriteOptions::default())?;
        }
        if let Some(text) = settings_text {
            fsutil::atomic_write_text(&settings, &text, WriteOptions::default())?;
        }
        Ok(())
    }

    /// For `purge`: delete every stored key and take HaryX's lines out of the default `.env`.
    /// The caller deletes the folder. Returns what was removed, for the report.
    pub fn purge(&self) -> Vec<String> {
        let Ok(reg) = self.read() else {
            return Vec::new();
        };
        let mut removed = Vec::new();
        for account in &reg.accounts {
            self.secrets
                .delete_account_credentials(&account.num.to_string(), SECRET_LABEL);
            removed.push(format!("Gemini key: {}", account.display()));
        }
        if let Err(e) = self.write_default(&[], None) {
            removed.push(format!("Gemini .env left as it was: {e}"));
        }
        removed
    }

    fn lock(&self) -> Result<FileLock> {
        std::fs::create_dir_all(&self.root)?;
        FileLock::lock(self.root.join(".lock"), LOCK_TIMEOUT)
    }

    fn read(&self) -> Result<Registry> {
        let text = read_or_empty(&self.registry_file())?;
        if text.trim().is_empty() {
            return Ok(Registry::default());
        }
        serde_json::from_str(&text).map_err(|e| {
            Error::Config(format!(
                "{} is damaged: {e}",
                self.registry_file().display()
            ))
        })
    }

    fn write(&self, reg: &Registry) -> Result<()> {
        let mut text = serde_json::to_string_pretty(reg)?;
        text.push('\n');
        fsutil::atomic_write_text(&self.registry_file(), &text, WriteOptions::default())?;
        Ok(())
    }

    fn registry_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }
}

fn find<'a>(reg: &'a Registry, target: &str) -> Result<&'a Account> {
    let target = target.trim();
    let by_num = target.parse::<i64>().ok();
    reg.accounts
        .iter()
        .find(|a| Some(a.num) == by_num)
        .or_else(|| {
            reg.accounts.iter().find(|a| {
                a.alias
                    .as_deref()
                    .is_some_and(|alias| alias.eq_ignore_ascii_case(target))
            })
        })
        .ok_or_else(|| Error::AccountNotFound(format!("no Gemini account '{target}'")))
}

fn ensure_alias_free(reg: &Registry, alias: &str, except: Option<i64>) -> Result<()> {
    let taken = reg.accounts.iter().any(|a| {
        Some(a.num) != except
            && a.alias
                .as_deref()
                .is_some_and(|other| other.eq_ignore_ascii_case(alias))
    });
    if taken {
        return Err(Error::Validation(format!(
            "another Gemini account is already called '{alias}'"
        )));
    }
    Ok(())
}

pub(crate) fn validate_alias(alias: &str) -> Result<String> {
    let alias = alias.trim();
    if alias.is_empty() || alias.len() > 40 {
        return Err(Error::Validation("an alias is 1 to 40 characters".into()));
    }
    if alias.parse::<i64>().is_ok() {
        return Err(Error::Validation(
            "an alias cannot be a number (numbers name accounts)".into(),
        ));
    }
    if alias.chars().any(char::is_control) {
        return Err(Error::Validation(
            "an alias cannot hold control characters".into(),
        ));
    }
    Ok(alias.to_owned())
}

/// A key, project or location: written into a `.env` line, so one printable word with no quotes.
fn validate_value(what: &str, value: &str) -> Result<String> {
    let value = value.trim();
    let ok = !value.is_empty()
        && value.len() <= 512
        && value
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '`' | '$' | '#' | '\\'));
    if !ok {
        return Err(Error::Validation(format!(
            "the {what} must be one word of letters, digits and punctuation, without quotes"
        )));
    }
    Ok(value.to_owned())
}

/// Shortest key accepted. Google's keys are 39 characters; a short one would be mostly visible in
/// the four-character hint that `list` shows.
const MIN_KEY_LEN: usize = 16;

fn validate_key(key: &str) -> Result<String> {
    let key = validate_value("API key", key)?;
    if key.len() < MIN_KEY_LEN {
        return Err(Error::Validation(format!(
            "that is too short for an API key ({MIN_KEY_LEN} characters at least)"
        )));
    }
    Ok(key)
}

fn key_hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    chars[chars.len().saturating_sub(4)..].iter().collect()
}

pub(crate) fn read_or_empty(path: &Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

fn append(path: &Path, line: &str) -> Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(line.as_bytes())?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
