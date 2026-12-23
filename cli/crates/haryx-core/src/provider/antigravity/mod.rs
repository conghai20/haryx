//! Antigravity CLI (`agy`) accounts: personal Google sign-ins (Free, Google One AI Pro and Ultra),
//! which moved from Gemini CLI to Antigravity on 2026-06-18 (plan: `docs/gemini-plan.md`).
//!
//! Each account is its own `agy` profile: `agy --app_data_dir=haryx-agy-<num>` with
//! `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` keeps that account's sign-in, conversations and settings
//! in `~/.gemini/haryx-agy-<num>/`, apart from the global keyring login a plain `agy` uses (tested
//! with two Google accounts side by side, 2026-12-04, agy 1.5.23). Both are undocumented, so
//! `doctor` pins a known-good minimum version.
//!
//! HaryX never opens the token file: it only checks that the file exists (signed in), reads the
//! email from agy's own log, reads quota through `agy usage --json`, and launches the unmodified
//! `agy`.
//!
//! Layout: the registry is `providers/antigravity/accounts.json` under the store root; the
//! profiles are where agy puts them, under `~/.gemini/`.

pub mod agy;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::fsutil::{self, WriteOptions};
use crate::locking::FileLock;
use crate::paths::{self, PathEnv};
use crate::provider::gemini::{read_or_empty, validate_alias};
use crate::{Error, Result};

/// Oldest agy whose profiles were tested (`--app_data_dir` and file token storage).
pub const MIN_VERSION: &str = "1.5.22";
/// Profile folder names under `~/.gemini/`; agy takes `--app_data_dir` relative to it.
const PROFILE_PREFIX: &str = "haryx-agy-";
/// The file agy keeps a profile's sign-in in. HaryX checks that it exists and never reads it.
const TOKEN_FILE: &str = "antigravity-oauth-token";
const PREVIOUS_TOKEN_FILE: &str = "antigravity-oauth-token.haryx-previous";
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// One Antigravity account: a profile HaryX made, and what agy said about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub num: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The folder name under `~/.gemini/` (`haryx-agy-3`).
    pub profile: String,
    pub added_at: i64,
}

impl Account {
    /// The alias, else the number.
    pub fn display(&self) -> String {
        self.alias.clone().unwrap_or_else(|| self.num.to_string())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    #[serde(default)]
    accounts: Vec<Account>,
    /// A `run` without an account uses the signed-in one with the most quota left.
    #[serde(
        default,
        rename = "autoSwitch",
        skip_serializing_if = "std::ops::Not::not"
    )]
    auto_switch: bool,
}

pub struct AntigravityStore {
    root: PathBuf,
    /// `~/.gemini`, the folder agy resolves `--app_data_dir` in.
    gemini_dir: PathBuf,
}

impl AntigravityStore {
    pub fn new(env: &PathEnv) -> Result<Self> {
        Ok(Self::at(&paths::store_root_in(env)?, &env.home))
    }

    /// The store under a given HaryX store root, with agy's profiles under `home/.gemini`.
    pub fn at(store_root: &Path, home: &Path) -> Self {
        AntigravityStore {
            root: store_root.join("providers").join("antigravity"),
            gemini_dir: home.join(".gemini"),
        }
    }

    pub fn from_process() -> Result<Self> {
        Self::new(&PathEnv::from_process()?)
    }

    pub fn list(&self) -> Result<Vec<Account>> {
        Ok(self.read()?.accounts)
    }

    /// Register a new profile. Signing in happens when agy first runs in it ([`agy::exec`]). A
    /// folder left at the new profile's name (an account removed by hand) is cleared first, so a
    /// new account never starts signed in as an old one.
    pub fn add(&self, alias: Option<&str>, now: i64) -> Result<Account> {
        let alias = alias.map(validate_alias).transpose()?;
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        if let Some(alias) = &alias {
            ensure_alias_free(&reg, alias, None)?;
        }
        let num = reg.accounts.iter().map(|a| a.num).max().unwrap_or(0) + 1;
        let account = Account {
            num,
            alias,
            profile: format!("{PROFILE_PREFIX}{num}"),
            added_at: now,
        };
        let dir = self.profile_dir(&account);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        reg.accounts.push(account.clone());
        self.write(&reg)?;
        Ok(account)
    }

    /// The user signs in to `num` again: a removal from every machine before `now` is over.
    pub fn mark_signed_in(&self, num: i64, now: i64) -> Result<()> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        if let Some(account) = reg.accounts.iter_mut().find(|a| a.num == num) {
            account.added_at = now;
        }
        self.write(&reg)
    }

    pub fn resolve(&self, target: &str) -> Result<Account> {
        find(&self.read()?, target).cloned()
    }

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

    /// Remove an account and its whole profile: sign-in, conversations and settings. A plain
    /// `agy`'s own login is not touched.
    pub fn remove(&self, target: &str) -> Result<Account> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        let account = find(&reg, target)?.clone();
        let dir = self.profile_dir(&account);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        reg.accounts.retain(|a| a.num != account.num);
        self.write(&reg)?;
        Ok(account)
    }

    /// Remove every profile HaryX made (uninstall).
    pub fn purge(&self) -> Vec<String> {
        let Ok(reg) = self.read() else {
            return Vec::new();
        };
        reg.accounts
            .iter()
            .filter_map(|a| {
                let dir = self.profile_dir(a);
                (dir.exists() && std::fs::remove_dir_all(&dir).is_err())
                    .then(|| format!("Antigravity profile left in place: {}", dir.display()))
            })
            .collect()
    }

    /// Whether a `run` without an account picks the one with the most quota left ([`most_left`]).
    pub fn auto_switch(&self) -> Result<bool> {
        Ok(self.read()?.auto_switch)
    }

    pub fn set_auto_switch(&self, on: bool) -> Result<()> {
        let _lock = self.lock()?;
        let mut reg = self.read()?;
        reg.auto_switch = on;
        self.write(&reg)
    }

    /// The account's profile folder.
    pub fn profile_dir(&self, account: &Account) -> PathBuf {
        self.gemini_dir.join(&account.profile)
    }

    /// Whether agy has a sign-in in the profile. Only the file's existence is checked.
    pub fn signed_in(&self, account: &Account) -> bool {
        self.token_path(account).is_file()
    }

    /// agy's saved sign-in in the profile (file token storage).
    pub(super) fn token_path(&self, account: &Account) -> PathBuf {
        self.profile_dir(account).join(TOKEN_FILE)
    }

    /// Where [`agy::sign_in`] keeps the old sign-in while a new one runs.
    pub(super) fn previous_token_path(&self, account: &Account) -> PathBuf {
        self.profile_dir(account).join(PREVIOUS_TOKEN_FILE)
    }

    /// Put back a sign-in set aside by a sign-in run that ended without a new one (it was
    /// cancelled or killed). A new sign-in, when there is one, wins and the old one is dropped.
    pub fn restore_sign_in(&self, account: &Account) -> Result<()> {
        let previous = self.previous_token_path(account);
        if !previous.is_file() {
            return Ok(());
        }
        if self.signed_in(account) {
            std::fs::remove_file(previous)?;
        } else {
            std::fs::rename(previous, self.token_path(account))?;
        }
        Ok(())
    }

    /// The Google account the profile last signed in as, from agy's own log.
    pub fn email(&self, account: &Account) -> Option<String> {
        agy::email_in_logs(&self.profile_dir(account))
    }

    /// The registry file, for its modification time (the sync's tiebreak for conflicting names).
    pub fn registry_path(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    fn lock(&self) -> Result<FileLock> {
        std::fs::create_dir_all(&self.root)?;
        FileLock::lock(self.root.join(".lock"), LOCK_TIMEOUT)
    }

    fn read(&self) -> Result<Registry> {
        let file = self.root.join("accounts.json");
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
        fsutil::atomic_write_text(
            &self.root.join("accounts.json"),
            &text,
            WriteOptions::default(),
        )?;
        Ok(())
    }
}

/// The account with the most quota left: the highest of each account's tightest window. Accounts
/// whose quota could not be read (signed out, offline) are skipped; a tie goes to the first.
pub fn most_left<'a>(
    rows: impl IntoIterator<Item = (&'a Account, &'a [agy::Quota])>,
) -> Option<&'a Account> {
    rows.into_iter()
        .filter_map(|(a, quota)| {
            let tightest = quota
                .iter()
                .map(|q| q.remaining_fraction)
                .reduce(f64::min)?;
            Some((a, tightest))
        })
        .fold(
            None,
            |best: Option<(&Account, f64)>, (a, left)| match best {
                Some((_, b)) if b >= left => best,
                _ => Some((a, left)),
            },
        )
        .map(|(a, _)| a)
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
        .ok_or_else(|| Error::AccountNotFound(format!("no Antigravity account '{target}'")))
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
            "another Antigravity account is already called '{alias}'"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, AntigravityStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = AntigravityStore::at(&tmp.path().join("store"), &tmp.path().join("home"));
        (tmp, store)
    }

    #[test]
    fn adds_numbers_and_profiles_in_order() {
        let (_tmp, store) = store();
        let a = store.add(Some("personal"), 10).unwrap();
        let b = store.add(None, 11).unwrap();
        assert_eq!((a.num, a.profile.as_str()), (1, "haryx-agy-1"));
        assert_eq!((b.num, b.profile.as_str()), (2, "haryx-agy-2"));
        assert_eq!(store.resolve("PERSONAL").unwrap().num, 1);
        assert_eq!(store.resolve("2").unwrap().num, 2);
        assert!(store.add(Some("personal"), 12).is_err());
        assert!(store.resolve("nope").is_err());
    }

    #[test]
    fn restore_puts_back_a_set_aside_sign_in_unless_a_new_one_was_saved() {
        let (_tmp, store) = store();
        let a = store.add(None, 1).unwrap();
        std::fs::create_dir_all(store.profile_dir(&a)).unwrap();
        store.restore_sign_in(&a).unwrap(); // nothing set aside: nothing to do
        assert!(!store.signed_in(&a));

        std::fs::write(store.previous_token_path(&a), "old").unwrap();
        store.restore_sign_in(&a).unwrap();
        assert_eq!(
            std::fs::read_to_string(store.token_path(&a)).unwrap(),
            "old"
        );
        assert!(!store.previous_token_path(&a).exists());

        std::fs::write(store.token_path(&a), "new").unwrap();
        std::fs::write(store.previous_token_path(&a), "old").unwrap();
        store.restore_sign_in(&a).unwrap();
        assert_eq!(
            std::fs::read_to_string(store.token_path(&a)).unwrap(),
            "new"
        );
        assert!(!store.previous_token_path(&a).exists());
    }

    #[test]
    fn signed_in_is_the_token_files_existence() {
        let (_tmp, store) = store();
        let a = store.add(None, 1).unwrap();
        assert!(!store.signed_in(&a));
        let dir = store.profile_dir(&a);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(TOKEN_FILE), "x").unwrap();
        assert!(store.signed_in(&a));
    }

    #[test]
    fn remove_deletes_the_profile_and_a_new_account_never_inherits_one() {
        let (_tmp, store) = store();
        let a = store.add(None, 1).unwrap();
        let dir = store.profile_dir(&a);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(TOKEN_FILE), "x").unwrap();
        store.remove("1").unwrap();
        assert!(!dir.exists());
        assert!(store.list().unwrap().is_empty());

        // A folder left at the next name (removed by hand from the registry) is cleared on add.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(TOKEN_FILE), "old").unwrap();
        let again = store.add(None, 2).unwrap();
        assert_eq!(again.profile, "haryx-agy-1");
        assert!(!store.signed_in(&again));
    }

    #[test]
    fn renames_and_purges() {
        let (_tmp, store) = store();
        let a = store.add(None, 1).unwrap();
        assert_eq!(
            store.set_alias("1", Some("work")).unwrap().alias.as_deref(),
            Some("work")
        );
        assert_eq!(store.set_alias("work", None).unwrap().alias, None);
        std::fs::create_dir_all(store.profile_dir(&a)).unwrap();
        assert!(store.purge().is_empty());
        assert!(!store.profile_dir(&a).exists());
    }

    fn quota(left: &[f64]) -> Vec<agy::Quota> {
        left.iter()
            .map(|&f| agy::Quota {
                group: "Gemini Models".into(),
                window: "weekly".into(),
                remaining_fraction: f,
                reset_time: None,
            })
            .collect()
    }

    #[test]
    fn most_left_ranks_by_each_accounts_tightest_window() {
        let (_tmp, store) = store();
        let a = store.add(None, 0).unwrap();
        let b = store.add(None, 0).unwrap();
        let c = store.add(None, 0).unwrap();
        let (qa, qb, qc) = (quota(&[0.9, 0.2]), quota(&[0.5, 0.6]), quota(&[]));
        let rows = [(&a, &qa[..]), (&b, &qb[..]), (&c, &qc[..])];
        assert_eq!(most_left(rows).map(|x| x.num), Some(b.num));
        let tie = [(&a, &qb[..]), (&b, &qb[..])];
        assert_eq!(most_left(tie).map(|x| x.num), Some(a.num));
        assert_eq!(most_left([(&c, &qc[..])]), None);
    }

    #[test]
    fn auto_switch_is_off_until_turned_on_and_survives_other_writes() {
        let (_tmp, store) = store();
        assert!(!store.auto_switch().unwrap());
        store.set_auto_switch(true).unwrap();
        store.add(Some("me"), 0).unwrap();
        assert!(store.auto_switch().unwrap());
        store.set_auto_switch(false).unwrap();
        assert!(!store.auto_switch().unwrap());
    }
}
