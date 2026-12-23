//! The slots of one swap tool: `<store>/providers/<id>/accounts.json` (no secrets) and one sealed
//! sign-in per slot, through the same [`CredentialStore`] as Claude's and Codex's slot backups
//! (Keychain service `haryx-<id>` on macOS, sealed `.enc` files elsewhere, DPAPI on Windows).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::autoswitch::{Settings, THRESHOLD_RANGE};
use super::tool::{Credential, Identity, Secret};
use crate::credentials::{CredentialStore, KeychainBackend, StoreHost, Tunables};
use crate::error::{Error, Result};
use crate::fsutil::{self, WriteOptions};
use crate::keychain;
use crate::locking::FileLock;
use crate::paths::{self, PathEnv};
use crate::provider::Provider;
use crate::provider::gemini::{read_or_empty, validate_alias};
use crate::provider::lease::{LeaseHost, LeaseSlot};
use registry::{Registry, apply_identity, ensure_alias_free, find, new_account};

const LOCK_TIMEOUT: Duration = Duration::from_secs(10);
const SWITCH_LOCK_TIMEOUT: Duration = Duration::from_secs(45);
/// The label each slot's sealed sign-in is filed under (the "email" of the credential store).
const SECRET_LABEL: &str = "sign-in";

/// One slot. Never holds a token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub num: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// [`Identity::key`]: the account's stable id.
    pub identity: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub credential: Credential,
    #[serde(default)]
    pub key_hint: Option<String>,
    /// Bumped on every change of the sealed sign-in, so sync spreads the newest.
    #[serde(default)]
    pub rev: u64,
    #[serde(default = "yes")]
    pub signed_in: bool,
    /// When the user last added or signed in to it here.
    #[serde(default)]
    pub added_at: i64,
}

fn yes() -> bool {
    true
}

impl LeaseSlot for Account {
    fn lease_key(&self) -> String {
        self.identity.clone()
    }
}

/// A slot's sign-in as sync carries it ([`SwapStore::take_synced`]).
pub struct Synced {
    pub secret: Secret,
    pub identity: Identity,
    pub rev: u64,
    pub signed_in: bool,
}

/// What [`SwapStore::save`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Added,
    Updated,
}

/// One tool's accounts on this machine.
pub struct SwapStore {
    provider: Provider,
    root: PathBuf,
    secrets: CredentialStore,
}

impl SwapStore {
    /// The store for a path environment, with the system keychain.
    pub fn from_env(env: &PathEnv, provider: Provider) -> Result<Self> {
        let root = paths::store_root_in(env)?;
        let keychain = Arc::new(keychain::Security::system());
        Ok(Self::at(
            &root,
            env,
            provider,
            keychain,
            Tunables::default(),
        ))
    }

    /// The store under a known HaryX store root.
    pub fn at(
        store_root: &Path,
        env: &PathEnv,
        provider: Provider,
        keychain: Arc<dyn KeychainBackend>,
        tunables: Tunables,
    ) -> Self {
        let root = store_root.join("providers").join(provider.name());
        let host = StoreHost {
            platform: env.os,
            credentials_dir: root.join("credentials"),
            sequence_file: root.join("accounts.json"),
            backup_service: format!("haryx-{}", provider.name()),
            keychain_account: keychain::keychain_account_name(),
            env: env.clone(),
        };
        SwapStore {
            provider,
            root,
            secrets: CredentialStore::with_keychain(host, keychain, tunables),
        }
    }

    pub fn provider(&self) -> Provider {
        self.provider
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The slots, and the active one's number.
    pub fn list(&self) -> Result<(Vec<Account>, Option<i64>)> {
        let reg = self.read()?;
        Ok((reg.accounts, reg.active))
    }

    /// The auto-switch policy (Grok, Copilot).
    pub fn settings(&self) -> Result<Settings> {
        Ok(self.read()?.settings)
    }

    pub fn set_settings(&self, settings: Settings) -> Result<()> {
        if !THRESHOLD_RANGE.contains(&settings.threshold) {
            return Err(Error::Validation(format!(
                "the auto-switch threshold is a percentage from {} to {}",
                THRESHOLD_RANGE.start(),
                THRESHOLD_RANGE.end()
            )));
        }
        self.update(|reg| {
            reg.settings = settings;
            Ok(())
        })
    }

    pub fn find(&self, target: &str) -> Result<Account> {
        find(&self.read()?, target, self.provider).cloned()
    }

    pub fn find_identity(&self, key: &str) -> Result<Option<Account>> {
        Ok(self
            .read()?
            .accounts
            .into_iter()
            .find(|a| a.identity == key))
    }

    /// Seal a sign-in into the slot holding its identity, else into `into` (which must hold the
    /// same identity: `login <num>`), else a new slot.
    pub fn save(
        &self,
        secret: &Secret,
        identity: &Identity,
        alias: Option<&str>,
        into: Option<i64>,
        now: i64,
    ) -> Result<(Account, Saved)> {
        let alias = alias.map(validate_alias).transpose()?;
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let existing = reg.accounts.iter().position(|a| a.identity == identity.key);
        if let Some(num) = into {
            let target = find(&reg, &num.to_string(), self.provider)?;
            if target.identity != identity.key {
                return Err(Error::Validation(format!(
                    "that sign-in is another account, not {} #{num}",
                    self.provider.label()
                )));
            }
        }
        if let Some(alias) = &alias {
            ensure_alias_free(&reg, alias, existing.map(|i| reg.accounts[i].num))?;
        }
        let (index, saved) = match existing {
            Some(i) => (i, Saved::Updated),
            None => {
                let num = reg.accounts.iter().map(|a| a.num).max().unwrap_or(0) + 1;
                reg.accounts.push(new_account(num, identity, now));
                (reg.accounts.len() - 1, Saved::Added)
            }
        };
        self.seal(reg.accounts[index].num, secret)?;
        let account = &mut reg.accounts[index];
        apply_identity(account, identity);
        account.signed_in = true;
        account.added_at = now;
        account.rev += 1;
        if alias.is_some() {
            account.alias = alias;
        }
        let account = account.clone();
        self.write(&reg)?;
        Ok((account, saved))
    }

    /// Take a sign-in sync brought into the slot holding its identity, else a new slot, with the
    /// row's `rev` and signed-in state as they are: the row already counts the change, so `rev`
    /// is not bumped (a bump would send the same sign-in back out as newer).
    pub fn take_synced(&self, synced: &Synced, now: i64) -> Result<Account> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let index = match reg
            .accounts
            .iter()
            .position(|a| a.identity == synced.identity.key)
        {
            Some(i) => i,
            None => {
                let num = reg.accounts.iter().map(|a| a.num).max().unwrap_or(0) + 1;
                reg.accounts.push(new_account(num, &synced.identity, now));
                reg.accounts.len() - 1
            }
        };
        self.seal(reg.accounts[index].num, &synced.secret)?;
        let account = &mut reg.accounts[index];
        apply_identity(account, &synced.identity);
        account.signed_in = synced.signed_in;
        account.rev = synced.rev;
        let account = account.clone();
        self.write(&reg)?;
        Ok(account)
    }

    /// Capture back: keep `secret` (the live sign-in, maybe rotated by the tool) in slot `num`.
    /// Returns whether it differed from the sealed copy. Refuses another account's sign-in.
    pub fn capture(&self, num: i64, secret: &Secret, identity: &Identity) -> Result<bool> {
        let account = self.find(&num.to_string())?;
        if account.identity != identity.key {
            return Err(Error::Validation(format!(
                "the live sign-in is not {} #{num}",
                self.provider.label()
            )));
        }
        if account.signed_in && self.sealed(&account).ok().as_ref() == Some(secret) {
            return Ok(false);
        }
        self.save(secret, identity, None, Some(num), account.added_at)?;
        Ok(true)
    }

    /// A slot's sealed sign-in.
    pub fn sealed(&self, account: &Account) -> Result<Secret> {
        let (text, failed) =
            self.secrets
                .read_account_credentials_ex(&account.num.to_string(), SECRET_LABEL, false);
        if failed || text.is_empty() {
            return Err(Error::CredentialRead(format!(
                "no saved sign-in for {} #{}",
                self.provider.label(),
                account.num
            )));
        }
        Ok(Secret::new(text))
    }

    fn seal(&self, num: i64, secret: &Secret) -> Result<()> {
        self.secrets
            .write_account_credentials(&num.to_string(), SECRET_LABEL, secret.expose())
    }

    /// Mark a slot signed in or out; a change bumps `rev`.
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

    /// Set or clear a slot's alias.
    pub fn set_alias(&self, target: &str, alias: Option<&str>) -> Result<Account> {
        let alias = alias.map(validate_alias).transpose()?;
        let provider = self.provider;
        let mut updated = None;
        self.update(|reg| {
            let num = find(reg, target, provider)?.num;
            if let Some(alias) = &alias {
                ensure_alias_free(reg, alias, Some(num))?;
            }
            let account = reg.accounts.iter_mut().find(|a| a.num == num);
            if let Some(account) = account {
                account.alias = alias.clone();
                updated = Some(account.clone());
            }
            Ok(())
        })?;
        updated.ok_or_else(|| Error::AccountNotFound(format!("no account '{target}'")))
    }

    /// Delete a slot and its sealed sign-in. The live sign-in is left alone.
    pub fn remove(&self, target: &str) -> Result<Account> {
        let provider = self.provider;
        let mut removed = None;
        self.update(|reg| {
            let account = find(reg, target, provider)?.clone();
            self.secrets
                .delete_account_credentials_strict(&account.num.to_string(), SECRET_LABEL)?;
            reg.accounts.retain(|a| a.num != account.num);
            if reg.active == Some(account.num) {
                reg.active = None;
            }
            removed = Some(account);
            Ok(())
        })?;
        removed.ok_or_else(|| Error::AccountNotFound(format!("no account '{target}'")))
    }

    /// Append `<unix seconds> <num>` to `switches.log`.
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

    /// The switches, oldest first: `(unix seconds, num)`.
    pub fn switches(&self) -> Vec<(i64, i64)> {
        let text = std::fs::read_to_string(self.root.join("switches.log")).unwrap_or_default();
        text.lines()
            .filter_map(|l| {
                let (at, num) = l.split_once(' ')?;
                Some((at.trim().parse().ok()?, num.trim().parse().ok()?))
            })
            .collect()
    }

    /// Held for a whole switch or add, so two never interleave.
    pub fn switch_lock(&self) -> Result<FileLock> {
        std::fs::create_dir_all(&self.root)?;
        FileLock::lock(self.root.join("switch.lock"), SWITCH_LOCK_TIMEOUT)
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
        let file = self.registry_file();
        let text = read_or_empty(&file)?;
        if text.trim().is_empty() {
            return Ok(Registry::default());
        }
        serde_json::from_str(&text)
            .map_err(|e| Error::Config(format!("{} is damaged: {e}", file.display())))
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

impl LeaseHost for SwapStore {
    fn lease_dir(&self) -> &Path {
        &self.root
    }
}

mod registry;
#[cfg(test)]
pub(crate) mod tests;
