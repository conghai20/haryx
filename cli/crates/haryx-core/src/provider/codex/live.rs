//! The live Codex sign-in: the one plain `codex`, the VS Code extension and the Codex app read. Codex
//! keeps it in one of three places, and HaryX reads and replaces it in the same place, the same way:
//!
//! - **file** (the default): `$CODEX_HOME/auth.json`, pretty JSON, replaced through a temp file and a
//!   rename while holding `$CODEX_HOME/auth.lock` (`login/src/auth/storage.rs`);
//! - **Direct keyring**: one keyring entry, service `Codex Auth`, account `cli|<hash>`, holding the
//!   compact JSON;
//! - **Secrets keyring**: `$CODEX_HOME/secrets/codex_auth.age`, an age (scrypt passphrase) file holding
//!   `{"version": 1, "secrets": {"global/CODEX_AUTH": "<the JSON>"}}`, whose passphrase sits in the
//!   keyring under service `codex`, account `secrets|<hash>` (`secrets/src/local.rs`).
//!
//! `<hash>` is the first 16 hex of the SHA-256 of the canonical `CODEX_HOME`. Which one applies comes
//! from `cli_auth_credentials_store` ([`LiveConfig::resolve`]).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use age::secrecy::SecretString;
use base64::Engine as _;
use rand::RngCore as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::auth::AuthJson;
use crate::credentials::KeychainBackend;
use crate::fsutil::{self, WriteOptions};
use crate::locking::FileLock;
use crate::{Error, Result};

pub const AUTH_FILE: &str = "auth.json";
/// The lock Codex holds around a read-modify-write of its file or Secrets store.
pub const AUTH_LOCK: &str = "auth.lock";
pub const DIRECT_SERVICE: &str = "Codex Auth";
pub const SECRETS_SERVICE: &str = "codex";
pub const SECRETS_FILE: &str = "codex_auth.age";
const SECRET_KEY: &str = "global/CODEX_AUTH";
const SECRETS_VERSION: u64 = 1;
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// `cli_auth_credentials_store`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreMode {
    File,
    Keyring,
    Auto,
    Ephemeral,
}

impl StoreMode {
    fn parse(s: &str) -> Option<StoreMode> {
        match s {
            "file" => Some(StoreMode::File),
            "keyring" => Some(StoreMode::Keyring),
            "auto" => Some(StoreMode::Auto),
            "ephemeral" => Some(StoreMode::Ephemeral),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            StoreMode::File => "file",
            StoreMode::Keyring => "keyring",
            StoreMode::Auto => "auto",
            StoreMode::Ephemeral => "ephemeral",
        }
    }
}

/// How the keyring holds the sign-in: the `secret_auth_storage` feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Direct,
    Secrets,
}

/// Where Codex keeps the live sign-in on this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveConfig {
    pub mode: StoreMode,
    pub layout: Layout,
}

impl LiveConfig {
    /// As Codex resolves it: the managed `requirements.toml`, then `config.toml` in `home`, then the
    /// system `config.toml`, then `file`. The layout: `[features] secret_auth_storage`, on by default
    /// on Windows only.
    pub fn resolve(home: &Path, system_dir: Option<&Path>) -> Result<LiveConfig> {
        let user = read_toml(&home.join("config.toml"))?;
        let system = match system_dir {
            Some(dir) => read_toml(&dir.join("config.toml"))?,
            None => Value::Null,
        };
        let required = match system_dir {
            Some(dir) => read_toml(&dir.join("requirements.toml"))?,
            None => Value::Null,
        };
        let mode_in = |v: &Value| -> Result<Option<StoreMode>> {
            match v.get("cli_auth_credentials_store").and_then(Value::as_str) {
                None => Ok(None),
                Some(s) => StoreMode::parse(s).map(Some).ok_or_else(|| {
                    Error::Config(format!(
                        "Codex's cli_auth_credentials_store is '{s}', which HaryX does not know"
                    ))
                }),
            }
        };
        let mode = mode_in(&required)?
            .or(mode_in(&user)?)
            .or(mode_in(&system)?)
            .unwrap_or(StoreMode::File);
        let feature = |v: &Value| {
            v.get("features")
                .and_then(|f| f.get("secret_auth_storage"))
                .and_then(Value::as_bool)
        };
        let secrets = feature(&user).or(feature(&system)).unwrap_or(cfg!(windows));
        let layout = if secrets {
            Layout::Secrets
        } else {
            Layout::Direct
        };
        Ok(LiveConfig { mode, layout })
    }

    /// `file`, `keyring (direct)`, `auto (secrets)`…, for `doctor` and messages.
    pub fn describe(self) -> String {
        match (self.mode, self.layout) {
            (StoreMode::File | StoreMode::Ephemeral, _) => self.mode.name().into(),
            (_, Layout::Direct) => format!("{} (direct keyring entry)", self.mode.name()),
            (_, Layout::Secrets) => format!("{} (encrypted secrets file)", self.mode.name()),
        }
    }
}

/// The folder of Codex's managed `requirements.toml` and system `config.toml`.
pub fn system_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| r"C:\ProgramData".into());
        Some(PathBuf::from(base).join("OpenAI").join("Codex"))
    } else {
        Some(PathBuf::from("/etc/codex"))
    }
}

fn read_toml(path: &Path) -> Result<Value> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(e) => return Err(e.into()),
    };
    let parsed: toml::Value = toml::from_str(&text)
        .map_err(|e| Error::Config(format!("{} is not valid TOML: {e}", path.display())))?;
    serde_json::to_value(parsed).map_err(|e| Error::Config(e.to_string()))
}

/// The first 16 hex of the SHA-256 of the canonical home: the keyring account suffix.
pub fn home_hash(home: &Path) -> String {
    let canonical = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    format!("{digest:x}")[..16].to_owned()
}

/// Codex's `auth.lock`, held while it lives ([`Live::lock`]).
#[must_use = "the lock is released when this is dropped"]
pub struct LiveLock {
    _file: Option<FileLock>,
}

/// The live sign-in of one `CODEX_HOME`.
pub struct Live {
    home: PathBuf,
    config: LiveConfig,
    keyring: Arc<dyn KeychainBackend>,
    /// The scrypt work factor for a Secrets file HaryX writes; `None` lets age pick (about 1 s).
    work_factor: Option<u8>,
}

impl Live {
    pub fn new(home: PathBuf, config: LiveConfig, keyring: Arc<dyn KeychainBackend>) -> Self {
        Live {
            home,
            config,
            keyring,
            work_factor: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_work_factor(mut self, log_n: u8) -> Self {
        self.work_factor = Some(log_n);
        self
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn config(&self) -> LiveConfig {
        self.config
    }

    fn auth_file(&self) -> PathBuf {
        self.home.join(AUTH_FILE)
    }

    fn refuse_ephemeral(&self) -> Result<()> {
        if self.config.mode == StoreMode::Ephemeral {
            return Err(Error::Config(
                "Codex is set to cli_auth_credentials_store = \"ephemeral\": it keeps no sign-in to \
                 switch. Set it to \"file\", \"keyring\" or \"auto\" in ~/.codex/config.toml."
                    .into(),
            ));
        }
        Ok(())
    }

    /// The live sign-in, or `None` when Codex is signed out. A keyring entry wins over the file, as
    /// in Codex; under `auto` a keyring that cannot be read falls back to the file.
    pub fn read(&self) -> Result<Option<AuthJson>> {
        self.read_raw()?.map(|t| AuthJson::parse(&t)).transpose()
    }

    /// The live sign-in's text, unparsed: what a switch backs up before replacing a sign-in HaryX
    /// can't keep in a slot.
    pub fn read_raw(&self) -> Result<Option<String>> {
        self.refuse_ephemeral()?;
        let text = match self.config.mode {
            StoreMode::File => self.read_file()?,
            StoreMode::Keyring => match self.read_keyring()? {
                Some(text) => Some(text),
                None => self.read_file()?,
            },
            StoreMode::Auto => match self.read_keyring() {
                Ok(Some(text)) => Some(text),
                Ok(None) => self.read_file()?,
                Err(e) => {
                    log::warn!("Codex keyring unreadable, reading auth.json instead: {e}");
                    self.read_file()?
                }
            },
            StoreMode::Ephemeral => None,
        };
        Ok(text)
    }

    /// Hold Codex's `auth.lock`, as Codex does around each read-modify-write of its sign-in
    /// (`CommittedStorage::lock_for_write`, `login/src/auth/storage_commit.rs`). Hold it from the
    /// read to the write: a running Codex that refreshes in between would otherwise have its rotated
    /// refresh token overwritten, and the slot that kept the old one would be refused
    /// (`refresh_token_reused`). Codex takes no lock for an ephemeral store, nor does this.
    pub fn lock(&self) -> Result<LiveLock> {
        if self.config.mode == StoreMode::Ephemeral {
            return Ok(LiveLock { _file: None });
        }
        let file = FileLock::lock(self.home.join(AUTH_LOCK), LOCK_TIMEOUT)?;
        Ok(LiveLock { _file: Some(file) })
    }

    /// Make `auth` the live sign-in, taking `auth.lock` for the write alone. A caller that read the
    /// live sign-in first holds [`Live::lock`] and calls [`Live::write_locked`] instead.
    pub fn write(&self, auth: &AuthJson) -> Result<()> {
        self.refuse_ephemeral()?;
        let held = self.lock()?;
        self.write_locked(&held, auth)
    }

    /// Make `auth` the live sign-in under a held [`Live::lock`]. Codex's other saved sign-ins
    /// (`other_sessions`) stay as the live sign-in has them: a slot's copy of them would be stale.
    /// Keyring stores delete `auth.json` afterwards, as Codex does; `auto` writes the file when the
    /// keyring refuses.
    pub fn write_locked(&self, _held: &LiveLock, auth: &AuthJson) -> Result<()> {
        self.refuse_ephemeral()?;
        let others = self
            .read_raw()
            .ok()
            .flatten()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|doc| doc.get("other_sessions").cloned())
            .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()));
        let auth = &auth.with_other_sessions(others.as_ref());
        match self.config.mode {
            StoreMode::File => self.write_file(auth),
            StoreMode::Keyring => {
                self.write_keyring(auth)?;
                self.remove_file()
            }
            StoreMode::Auto => match self.write_keyring(auth) {
                Ok(()) => self.remove_file(),
                Err(e) => {
                    log::warn!("Codex keyring refused the sign-in, writing auth.json: {e}");
                    self.write_file(auth)
                }
            },
            StoreMode::Ephemeral => Ok(()),
        }
    }

    fn read_file(&self) -> Result<Option<String>> {
        match std::fs::read_to_string(self.auth_file()) {
            Ok(text) if text.trim().is_empty() => Ok(None),
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn write_file(&self, auth: &AuthJson) -> Result<()> {
        std::fs::create_dir_all(&self.home)?;
        let opts = WriteOptions {
            mode: 0o600,
            follow_symlinks: true,
        };
        fsutil::atomic_write_text(&self.auth_file(), &auth.to_pretty(), opts)?;
        Ok(())
    }

    fn remove_file(&self) -> Result<()> {
        match std::fs::remove_file(self.auth_file()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    fn direct_account(&self) -> String {
        format!("cli|{}", home_hash(&self.home))
    }

    fn secrets_account(&self) -> String {
        format!("secrets|{}", home_hash(&self.home))
    }

    fn secrets_path(&self) -> PathBuf {
        self.home.join("secrets").join(SECRETS_FILE)
    }

    fn read_keyring(&self) -> Result<Option<String>> {
        match self.config.layout {
            Layout::Direct => self
                .keyring
                .get_password(DIRECT_SERVICE, &self.direct_account())
                .map_err(|e| Error::Credential(format!("Codex keyring entry: {e}"))),
            Layout::Secrets => Ok(self
                .read_secrets()?
                .and_then(|file| file["secrets"][SECRET_KEY].as_str().map(str::to_owned))),
        }
    }

    fn write_keyring(&self, auth: &AuthJson) -> Result<()> {
        match self.config.layout {
            Layout::Direct => self
                .keyring
                .set_password(DIRECT_SERVICE, &self.direct_account(), &auth.to_compact())
                .map_err(|e| Error::Credential(format!("Codex keyring entry: {e}"))),
            Layout::Secrets => self.write_secret(auth),
        }
    }

    fn passphrase(&self, create: bool) -> Result<Option<String>> {
        let account = self.secrets_account();
        let found = self
            .keyring
            .get_password(SECRETS_SERVICE, &account)
            .map_err(|e| Error::Credential(format!("Codex secrets key: {e}")))?;
        if found.is_some() || !create {
            return Ok(found);
        }
        let mut bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        let made = base64::engine::general_purpose::STANDARD.encode(bytes);
        self.keyring
            .set_password(SECRETS_SERVICE, &account, &made)
            .map_err(|e| Error::Credential(format!("Codex secrets key: {e}")))?;
        Ok(Some(made))
    }

    /// The decrypted secrets file, `None` when there is no file or no key for it.
    fn read_secrets(&self) -> Result<Option<Value>> {
        let cipher = match std::fs::read(self.secrets_path()) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let Some(passphrase) = self.passphrase(false)? else {
            return Ok(None);
        };
        let plain = decrypt(&cipher, &passphrase)?;
        let file: Value = serde_json::from_slice(&plain)
            .map_err(|e| Error::Config(format!("Codex's secrets file is not JSON: {e}")))?;
        let version = file.get("version").and_then(Value::as_u64).unwrap_or(0);
        if version > SECRETS_VERSION {
            return Err(Error::Config(format!(
                "Codex's secrets file is version {version}, newer than HaryX reads"
            )));
        }
        Ok(Some(file))
    }

    /// Replace the sign-in in the secrets file, keeping every other secret and the passphrase.
    fn write_secret(&self, auth: &AuthJson) -> Result<()> {
        std::fs::create_dir_all(self.home.join("secrets"))?;
        let mut file = self
            .read_secrets()?
            .unwrap_or_else(|| json!({"version": SECRETS_VERSION, "secrets": {}}));
        if !file["secrets"].is_object() {
            file["secrets"] = json!({});
        }
        file["version"] = json!(SECRETS_VERSION);
        file["secrets"][SECRET_KEY] = Value::String(auth.to_compact());
        let passphrase = self
            .passphrase(true)?
            .ok_or_else(|| Error::Credential("Codex secrets key could not be made".into()))?;
        let plain = serde_json::to_vec(&file)?;
        let cipher = encrypt(&plain, &passphrase, self.work_factor)?;
        let opts = WriteOptions {
            mode: 0o600,
            ..WriteOptions::default()
        };
        fsutil::atomic_write_bytes(&self.secrets_path(), &cipher, opts)?;
        Ok(())
    }
}

fn encrypt(plain: &[u8], passphrase: &str, work_factor: Option<u8>) -> Result<Vec<u8>> {
    let mut recipient = age::scrypt::Recipient::new(SecretString::from(passphrase.to_owned()));
    if let Some(log_n) = work_factor {
        recipient.set_work_factor(log_n);
    }
    let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as _))
        .map_err(|e| Error::General(format!("Could not encrypt Codex's secrets: {e}")))?;
    let mut out = Vec::new();
    let mut writer = encryptor
        .wrap_output(&mut out)
        .map_err(|e| Error::General(format!("Could not encrypt Codex's secrets: {e}")))?;
    writer.write_all(plain)?;
    writer.finish()?;
    Ok(out)
}

fn decrypt(cipher: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    let decryptor = age::Decryptor::new(cipher)
        .map_err(|e| Error::Config(format!("Codex's secrets file is not an age file: {e}")))?;
    let identity = age::scrypt::Identity::new(SecretString::from(passphrase.to_owned()));
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|e| Error::Credential(format!("Codex's secrets file did not open: {e}")))?;
    let mut out = Vec::new();
    reader.read_to_end(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests;
