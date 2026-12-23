//! The Codex slots: `sequence.json` (no secrets) and one sealed copy of each account's sign-in.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::auth::{AuthJson, Identity};
use super::live::{Live, LiveConfig};
use super::{Kind, SECRET_SERVICE};
use crate::credentials::{CredentialStore, KeychainBackend, StoreHost, Tunables};
use crate::fsutil::{self, WriteOptions};
use crate::keychain::{self, Security};
use crate::locking::FileLock;
use crate::paths::{self, PathEnv};
use crate::provider::gemini::{read_or_empty, validate_alias};
use crate::{Error, Result};

/// The second half of each sealed copy's name, after the account number.
const SECRET_LABEL: &str = "codex";
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);
/// A slot lock can be held across one token request (20 s timeout), so wait a little longer.
const SLOT_LOCK_TIMEOUT: Duration = Duration::from_secs(45);
/// Auto-switch moves off an account once a window reaches this percentage.
pub const DEFAULT_THRESHOLD: f64 = 95.0;

/// One slot, as stored and as listed. Never holds a token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub num: i64,
    pub alias: Option<String>,
    pub credential: Kind,
    pub email: Option<String>,
    pub plan: Option<String>,
    /// `chatgpt_account_id`.
    pub account_id: Option<String>,
    /// `chatgpt_user_id`.
    pub user_id: Option<String>,
    pub key_hint: Option<String>,
    /// A hash of the API key, to recognise it again. Not a secret, but not listed either.
    #[serde(default)]
    pub key_fingerprint: Option<String>,
    /// False once a refresh was refused for good; "Sign in again" sets it back.
    #[serde(default = "yes")]
    pub signed_in: bool,
    /// Bumped on every new sealed copy (sync keeps the newest).
    #[serde(default)]
    pub rev: u64,
    /// When the user last added or signed in to it here.
    pub added_at: i64,
}

fn yes() -> bool {
    true
}

impl Account {
    /// `#2 (work)`, for messages.
    pub fn display(&self) -> String {
        match &self.alias {
            Some(alias) => format!("#{} ({alias})", self.num),
            None => format!("#{}", self.num),
        }
    }

    /// The slot's identity, as [`Identity::key`] spells it.
    pub fn identity_key(&self) -> String {
        self.identity().key()
    }

    pub fn identity(&self) -> Identity {
        Identity {
            kind: self.credential,
            email: self.email.clone(),
            plan: self.plan.clone(),
            account_id: self.account_id.clone(),
            user_id: self.user_id.clone(),
            key_hint: self.key_hint.clone(),
            key_fingerprint: self.key_fingerprint.clone(),
        }
    }

    /// The account's name in messages: alias, else email or key hint.
    pub fn name(&self) -> String {
        match &self.alias {
            Some(alias) => format!("{} ({alias})", self.identity().label()),
            None => self.identity().label(),
        }
    }
}

/// The Codex auto-switch policy. Off until the user turns it on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub auto_switch: bool,
    #[serde(default = "default_threshold")]
    pub threshold: f64,
    /// Whether API-key slots take over when every ChatGPT slot is spent (they cost money).
    #[serde(default)]
    pub api_keys_as_overflow: bool,
}

fn default_threshold() -> f64 {
    DEFAULT_THRESHOLD
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            auto_switch: false,
            threshold: DEFAULT_THRESHOLD,
            api_keys_as_overflow: false,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    #[serde(default)]
    active: Option<i64>,
    #[serde(default)]
    accounts: Vec<Account>,
    #[serde(default)]
    settings: Settings,
}

/// A sign-in as sync carries it ([`CodexStore::take_synced`]).
#[derive(Clone, Debug)]
pub struct Synced {
    pub auth: AuthJson,
    pub rev: u64,
    pub signed_in: bool,
}

/// What [`CodexStore::save`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Added,
    Updated,
}

/// The Codex accounts on this machine.
pub struct CodexStore {
    root: PathBuf,
    codex_home: PathBuf,
    system_dir: Option<PathBuf>,
    secrets: CredentialStore,
    live_keyring: Arc<dyn KeychainBackend>,
    /// The `codex` to run; `None` looks it up on PATH.
    codex_bin: Option<PathBuf>,
}

impl CodexStore {
    /// The store for a path environment. `codex_home` is the `CODEX_HOME` a plain `codex` uses.
    pub fn new(
        env: &PathEnv,
        codex_home: PathBuf,
        keychain: Arc<dyn KeychainBackend>,
        live_keyring: Arc<dyn KeychainBackend>,
        tunables: Tunables,
    ) -> Result<Self> {
        let store_root = paths::store_root_in(env)?;
        Ok(Self::at(
            &store_root,
            env,
            codex_home,
            keychain,
            live_keyring,
            tunables,
        ))
    }

    /// The store under a known haryx store root (sync, which already has it).
    pub fn at(
        store_root: &Path,
        env: &PathEnv,
        codex_home: PathBuf,
        keychain: Arc<dyn KeychainBackend>,
        live_keyring: Arc<dyn KeychainBackend>,
        tunables: Tunables,
    ) -> Self {
        let root = store_root.join("providers").join("codex");
        let host = StoreHost {
            platform: env.os,
            credentials_dir: root.join("credentials"),
            sequence_file: root.join("sequence.json"),
            backup_service: SECRET_SERVICE.into(),
            keychain_account: keychain::keychain_account_name(),
            env: env.clone(),
        };
        CodexStore {
            root,
            codex_home,
            system_dir: super::live::system_dir(),
            secrets: CredentialStore::with_keychain(host, keychain, tunables),
            live_keyring,
            codex_bin: None,
        }
    }

    /// `CODEX_HOME` when set, else `~/.codex`.
    pub fn default_home_for(home: &Path) -> PathBuf {
        std::env::var_os("CODEX_HOME")
            .filter(|v| !v.is_empty())
            .map_or_else(|| home.join(".codex"), PathBuf::from)
    }

    /// The store for this process.
    pub fn from_process() -> Result<Self> {
        let env = PathEnv::from_process()?;
        let codex_home = Self::default_home_for(&env.home);
        Self::new(
            &env,
            codex_home,
            Arc::new(Security::system()),
            super::keyring::system(),
            Tunables::default(),
        )
    }

    /// Where Codex's managed `requirements.toml` lives; tests point it at a sandbox.
    pub fn with_system_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.system_dir = dir;
        self
    }

    /// Run this `codex` instead of the one on PATH.
    pub fn with_codex_bin(mut self, bin: PathBuf) -> Self {
        self.codex_bin = Some(bin);
        self
    }

    /// The `codex` HaryX runs.
    pub fn codex_bin(&self) -> Result<PathBuf> {
        match &self.codex_bin {
            Some(bin) => Ok(bin.clone()),
            None => super::login::codex_bin(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn codex_home(&self) -> &Path {
        &self.codex_home
    }

    /// The live sign-in, in the store Codex is set to use.
    pub fn live(&self) -> Result<Live> {
        let config = LiveConfig::resolve(&self.codex_home, self.system_dir.as_deref())?;
        Ok(Live::new(
            self.codex_home.clone(),
            config,
            self.live_keyring.clone(),
        ))
    }

    /// Every account, in number order, and the active one's number.
    pub fn list(&self) -> Result<(Vec<Account>, Option<i64>)> {
        let reg = self.read()?;
        Ok((reg.accounts, reg.active))
    }

    pub fn settings(&self) -> Result<Settings> {
        Ok(self.read()?.settings)
    }

    pub fn set_settings(&self, settings: Settings) -> Result<()> {
        if !(1.0..=100.0).contains(&settings.threshold) {
            return Err(Error::Validation(
                "the auto-switch threshold is a percentage from 1 to 100".into(),
            ));
        }
        self.update(|reg| {
            reg.settings = settings;
            Ok(())
        })
    }

    /// The account a number or alias (any case) names.
    pub fn resolve(&self, target: &str) -> Result<Account> {
        find(&self.read()?, target).cloned()
    }

    /// The slot holding this identity, if any.
    pub fn find_identity(&self, identity: &Identity) -> Result<Option<Account>> {
        let key = identity.key();
        Ok(self
            .read()?
            .accounts
            .into_iter()
            .find(|a| a.identity_key() == key))
    }

    /// Seal a sign-in into its slot: the slot already holding this identity, else `into` (which must
    /// be that identity's slot or empty of it), else a new slot.
    pub fn save(
        &self,
        auth: &AuthJson,
        alias: Option<&str>,
        into: Option<i64>,
        now: i64,
    ) -> Result<(Account, Saved)> {
        // A slot keeps its own sign-in only, never Codex's other ones (see `seal`).
        let auth = &auth.without_other_sessions();
        let identity = auth.identity()?;
        let alias = alias.map(validate_alias).transpose()?;
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let key = identity.key();
        let existing = reg.accounts.iter().position(|a| a.identity_key() == key);
        if let Some(num) = into {
            let target = find(&reg, &num.to_string())?;
            if existing.is_some_and(|i| reg.accounts[i].num != num) || target.identity_key() != key
            {
                return Err(Error::Validation(format!(
                    "that sign-in is {}, not the account in Codex slot {}",
                    identity.label(),
                    target.display()
                )));
            }
        }
        if let Some(alias) = &alias {
            ensure_alias_free(&reg, alias, existing.map(|i| reg.accounts[i].num))?;
        }
        // Only a real change bumps `rev`: sync ranks copies by it after their age.
        let unchanged = existing.is_some_and(|i| {
            let a = &reg.accounts[i];
            a.signed_in && self.sealed(a).ok().as_ref() == Some(auth)
        });
        let (index, saved) = match existing {
            Some(i) => (i, Saved::Updated),
            None => {
                let num = reg.accounts.iter().map(|a| a.num).max().unwrap_or(0) + 1;
                reg.accounts.push(Account {
                    num,
                    alias: None,
                    credential: identity.kind,
                    email: None,
                    plan: None,
                    account_id: identity.account_id.clone(),
                    user_id: identity.user_id.clone(),
                    key_hint: identity.key_hint.clone(),
                    key_fingerprint: identity.key_fingerprint.clone(),
                    signed_in: true,
                    rev: 0,
                    added_at: now,
                });
                (reg.accounts.len() - 1, Saved::Added)
            }
        };
        let account = &mut reg.accounts[index];
        account.email = identity.email.clone();
        account.plan = identity.plan.clone();
        account.signed_in = true;
        account.added_at = now;
        if !unchanged {
            account.rev += 1;
        }
        if alias.is_some() {
            account.alias = alias;
        }
        let account = account.clone();
        if !unchanged {
            self.seal(account.num, auth)?;
        }
        self.write(&reg)?;
        Ok((account, saved))
    }

    /// Keep newer tokens for an existing slot (captured from the live sign-in, or refreshed). The
    /// identity must be the slot's.
    pub fn store_rotation(&self, num: i64, auth: &AuthJson) -> Result<Account> {
        let auth = &auth.without_other_sessions();
        let key = auth.identity()?.key();
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let account = reg
            .accounts
            .iter_mut()
            .find(|a| a.num == num)
            .ok_or_else(|| Error::AccountNotFound(format!("no Codex account #{num}")))?;
        if account.identity_key() != key {
            return Err(Error::Validation(format!(
                "those tokens are not Codex account {}'s",
                account.display()
            )));
        }
        if account.signed_in && self.sealed(account).ok().as_ref() == Some(auth) {
            return Ok(account.clone());
        }
        account.rev += 1;
        account.signed_in = true;
        let account = account.clone();
        self.seal(num, auth)?;
        self.write(&reg)?;
        Ok(account)
    }

    /// Take a sign-in another machine synced: the slot holding its identity (else a new one)
    /// gets its sealed copy, its `rev` and its signed-in state exactly as synced. Rotations made
    /// here bump `rev` instead ([`Self::store_rotation`]). Refused when the slot's sealed copy is
    /// strictly newer: its refresh token is the live one, and the synced one is revoked.
    pub fn take_synced(&self, synced: &Synced, now: i64) -> Result<Account> {
        let identity = synced.auth.identity()?;
        let key = identity.key();
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let index = match reg.accounts.iter().position(|a| a.identity_key() == key) {
            Some(i) => i,
            None => {
                let num = reg.accounts.iter().map(|a| a.num).max().unwrap_or(0) + 1;
                reg.accounts.push(Account {
                    num,
                    alias: None,
                    credential: identity.kind,
                    email: None,
                    plan: None,
                    account_id: identity.account_id.clone(),
                    user_id: identity.user_id.clone(),
                    key_hint: identity.key_hint.clone(),
                    key_fingerprint: identity.key_fingerprint.clone(),
                    signed_in: true,
                    rev: 0,
                    added_at: now,
                });
                reg.accounts.len() - 1
            }
        };
        if let Ok(sealed) = self.sealed(&reg.accounts[index])
            && sealed.is_newer_than(&synced.auth)
        {
            return Err(Error::Validation(format!(
                "Codex account {} here has newer tokens than the synced copy",
                reg.accounts[index].display()
            )));
        }
        let account = &mut reg.accounts[index];
        account.email = identity.email.clone();
        account.plan = identity.plan.clone();
        account.signed_in = synced.signed_in;
        account.rev = synced.rev;
        let account = account.clone();
        self.seal(account.num, &synced.auth)?;
        self.write(&reg)?;
        Ok(account)
    }

    /// The slot's sealed sign-in.
    pub fn sealed(&self, account: &Account) -> Result<AuthJson> {
        let (text, unreadable) =
            self.secrets
                .read_account_credentials_ex(&account.num.to_string(), SECRET_LABEL, false);
        if text.is_empty() {
            let why = if unreadable {
                "could not be read"
            } else {
                "is missing"
            };
            return Err(Error::CredentialRead(format!(
                "the sign-in of Codex account {} {why}; sign in again with \
                 `haryx ai --provider codex add`",
                account.display()
            )));
        }
        AuthJson::parse(&text)
    }

    /// Without Codex's `other_sessions`: their refresh tokens rotate in the live sign-in, so a
    /// slot's copy would go stale and, written back, undo Codex's newer ones.
    fn seal(&self, num: i64, auth: &AuthJson) -> Result<()> {
        let auth = auth.without_other_sessions();
        self.secrets
            .write_account_credentials(&num.to_string(), SECRET_LABEL, &auth.to_compact())
    }

    /// Mark a slot signed in or out. A change bumps `rev`, so sync spreads it.
    pub fn set_signed_in(&self, num: i64, signed_in: bool) -> Result<()> {
        self.update(|reg| {
            if let Some(a) = reg
                .accounts
                .iter_mut()
                .find(|a| a.num == num && a.signed_in != signed_in)
            {
                a.signed_in = signed_in;
                a.rev += 1;
            }
            Ok(())
        })
    }

    pub fn set_active(&self, num: Option<i64>) -> Result<()> {
        self.update(|reg| {
            reg.active = num;
            Ok(())
        })
    }

    /// Set or clear an account's alias.
    pub fn set_alias(&self, target: &str, alias: Option<&str>) -> Result<Account> {
        let alias = alias.map(validate_alias).transpose()?;
        let mut updated = None;
        self.update(|reg| {
            let num = find(reg, target)?.num;
            if let Some(alias) = &alias {
                ensure_alias_free(reg, alias, Some(num))?;
            }
            let account = reg
                .accounts
                .iter_mut()
                .find(|a| a.num == num)
                .expect("found above");
            account.alias = alias.clone();
            updated = Some(account.clone());
            Ok(())
        })?;
        Ok(updated.expect("set above"))
    }

    /// Remove a slot and its sealed copy. The live sign-in is left alone: removing the active slot
    /// leaves Codex signed in as it is, just no longer managed.
    pub fn remove(&self, target: &str) -> Result<Account> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let account = find(&reg, target)?.clone();
        self.secrets
            .delete_account_credentials_strict(&account.num.to_string(), SECRET_LABEL)?;
        if reg.active == Some(account.num) {
            reg.active = None;
        }
        reg.accounts.retain(|a| a.num != account.num);
        self.write(&reg)?;
        Ok(account)
    }

    /// Append a switch-log line.
    pub fn log_switch(&self, now: i64, num: i64) -> Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(&self.root)?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("switches.log"))?;
        file.write_all(format!("{now} {num}\n").as_bytes())?;
        Ok(())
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

    /// For `purge`: delete every sealed copy. The caller deletes the folder.
    pub fn purge(&self) -> Vec<String> {
        let Ok(reg) = self.read() else {
            return Vec::new();
        };
        reg.accounts
            .iter()
            .map(|a| {
                self.secrets
                    .delete_account_credentials(&a.num.to_string(), SECRET_LABEL);
                format!("Codex sign-in: {}", a.display())
            })
            .collect()
    }

    /// A lock for a whole switch or repair, separate from the registry's own.
    /// Held across a slot's refresh (re-read, active check, token request, seal) and by a switch to
    /// that slot, so a slot never turns active mid-refresh and two processes never spend the same
    /// refresh token. Taken after [`Self::switch_lock`] when both are held.
    pub(crate) fn slot_lock(&self, num: i64) -> Result<FileLock> {
        let dir = self.root.join("locks");
        std::fs::create_dir_all(&dir)?;
        FileLock::lock(dir.join(format!("slot-{num}.lock")), SLOT_LOCK_TIMEOUT)
    }

    pub(crate) fn switch_lock(&self) -> Result<FileLock> {
        std::fs::create_dir_all(&self.root)?;
        FileLock::lock(self.root.join("switch.lock"), LOCK_TIMEOUT)
    }

    fn lock(&self) -> Result<FileLock> {
        std::fs::create_dir_all(&self.root)?;
        FileLock::lock(self.root.join(".lock"), LOCK_TIMEOUT)
    }

    fn update(&self, change: impl FnOnce(&mut Registry) -> Result<()>) -> Result<()> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        change(&mut reg)?;
        self.write(&reg)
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
        self.root.join("sequence.json")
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
        .ok_or_else(|| Error::AccountNotFound(format!("no Codex account '{target}'")))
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
            "another Codex account is already called '{alias}'"
        )));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
