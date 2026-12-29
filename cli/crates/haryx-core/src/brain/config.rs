//! What this machine keeps about its second brain, under `<store>/brain/`:
//!
//! - `config.json`: the user's choices here (the vault folder, the branch, paused, background sync,
//!   the GitHub sign-in git uses).
//!   None of it syncs: folders differ per machine. The repository is the synced `brain.repo` setting.
//! - `state.json`: what the last sync left (time, error, failures in a row, conflicted notes, the way
//!   in git last used, the agents the skill was linked into, the workflows applied here).

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil::{WriteOptions, atomic_write_text};

pub const DEFAULT_BRANCH: &str = "main";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrainConfig {
    /// The vault folder. Always the user's choice; never defaulted.
    pub path: Option<PathBuf>,
    pub branch: String,
    pub paused: bool,
    /// The background sync is installed (the user's wish; the scheduler holds the truth).
    pub schedule: bool,
    /// The way in git uses here (`wecoap`, `gh` or `token`); `None` tries each in turn. Kept as the
    /// word so a newer CLI's way never fails the whole read.
    pub auth: Option<String>,
}

impl BrainConfig {
    pub fn chosen_way(&self) -> Option<super::auth::Way> {
        self.auth.as_deref().and_then(super::auth::Way::parse)
    }
}

impl Default for BrainConfig {
    fn default() -> Self {
        BrainConfig {
            path: None,
            branch: DEFAULT_BRANCH.into(),
            paused: false,
            schedule: false,
            auth: None,
        }
    }
}

/// Why a sync failed, as `error.kind` in the status contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    Auth,
    LfsQuota,
    GitMissing,
    LfsMissing,
    Network,
    /// GitHub refused a file over its size limit.
    TooLarge,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncFailure {
    pub kind: ErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedAgent {
    pub agent: String,
    pub reason: String,
}

/// A file the sync left out, as `skippedFiles[]` in the status contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFile {
    /// Vault-relative; for a Notion file, its name.
    pub path: String,
    /// The file's size; 0 when not known.
    pub bytes: u64,
    pub reason: SkipReason,
}

/// Why a file was left out, as `skippedFiles[].reason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkipReason {
    /// Over GitHub's limit for a file kept in git: it stays on this machine only.
    TooLarge,
    /// Over Git LFS's limit for one file: it stays on this machine only.
    TooLargeForLfs,
    /// git could not read it (permissions, a locked file).
    Unreadable,
    /// A Notion file too large or failing to download: the note keeps Notion's link, which
    /// expires within the hour.
    NotionLink,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrainState {
    pub last_sync_at: Option<String>,
    pub error: Option<SyncFailure>,
    pub failed_syncs: u32,
    /// When the last failed sync began; the background sync waits longer after each one.
    pub last_failed_at: Option<String>,
    /// Vault-relative notes that got conflict markers and have not been checked clean since.
    pub conflicts: Vec<String>,
    /// When the current conflict began (pushes held since then); `None` without one.
    pub conflict_since: Option<String>,
    /// `wecoap`, `gh` or `token`: the way in the credential helper last answered with.
    pub auth: Option<String>,
    pub agents_linked: Vec<String>,
    pub agents_skipped: Vec<SkippedAgent>,
    /// Files the last sync that staged changes left out.
    pub skipped_files: Vec<SkippedFile>,
    /// What each connection's last step on this machine left, by service (`notion`).
    pub connections: std::collections::BTreeMap<String, ConnectionState>,
    /// The workflows applied on this machine, by name. Never synced: each machine approves its own.
    pub workflows: std::collections::BTreeMap<String, AppliedWorkflow>,
}

/// A workflow applied here: the hash of the text approved, and where its skill was linked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppliedWorkflow {
    pub sha256: String,
    pub agents_linked: Vec<String>,
    pub agents_skipped: Vec<SkippedAgent>,
    /// When the background sync runs it here; gone with the approval.
    pub schedule: Option<WorkflowSchedule>,
    /// The last run here, by the schedule or by hand.
    pub last_run: Option<WorkflowRun>,
}

/// How often a workflow runs, as `workflows[].schedule` in the contract. Checked by
/// [`crate::brain::workflow::schedule::check`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowSchedule {
    /// The provider that runs it (`claude`, `codex`).
    pub provider: String,
    pub repeat: Repeat,
    /// `HH:MM` on this machine's clock, for `daily` and `weekly`.
    pub time: Option<String>,
    /// `mon` … `sun`, for `weekly`.
    pub weekday: Option<String>,
    /// 1 to 24, for `hours`.
    pub hours: Option<u32>,
    /// When it was set: the first run is the first time due after it.
    pub since: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Repeat {
    Daily,
    Weekly,
    Hours,
}

/// A workflow's last run, as `workflows[].lastRun` in the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRun {
    /// When it started.
    pub at: String,
    pub provider: String,
    pub scheduled: bool,
    /// The note it wrote, relative to the vault, on success.
    pub note: Option<String>,
    /// Why it failed.
    pub error: Option<String>,
}

/// One connection's last step here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectionState {
    pub last_sync_at: Option<String>,
    /// Why the last step stopped or skipped items; cleared by a step without one.
    pub error: Option<String>,
    /// Files the last step could not copy into the vault.
    pub skipped_files: Vec<SkippedFile>,
}

/// `<store>/brain`.
#[derive(Debug, Clone)]
pub struct BrainStore {
    root: PathBuf,
}

impl BrainStore {
    pub fn at(store_root: &Path) -> Self {
        BrainStore {
            root: store_root.join("brain"),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    fn state_path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn log_path(&self) -> PathBuf {
        self.root.join("sync.log")
    }

    pub fn config(&self) -> BrainConfig {
        read_json(&self.config_path())
    }

    pub fn save_config(&self, config: &BrainConfig) -> Result<()> {
        write_json(&self.config_path(), config)
    }

    pub fn state(&self) -> BrainState {
        read_json(&self.state_path())
    }

    pub fn save_state(&self, state: &BrainState) -> Result<()> {
        write_json(&self.state_path(), state)
    }

    /// Forget this machine's vault: no folder, no schedule, nothing recorded. The branch and the
    /// chosen sign-in are kept, and the synced `brain.repo` setting is not touched, so the setup is
    /// offered again.
    pub fn forget(&self) -> Result<()> {
        let kept = self.config();
        let config = BrainConfig {
            branch: kept.branch,
            auth: kept.auth,
            ..BrainConfig::default()
        };
        self.save_config(&config)?;
        self.save_state(&BrainState::default())
    }

    /// Read, change and write the state.
    pub fn update_state(&self, change: impl FnOnce(&mut BrainState)) -> Result<BrainState> {
        let mut state = self.state();
        change(&mut state);
        self.save_state(&state)?;
        Ok(state)
    }
}

/// A missing or unreadable file reads as the default: the files are this machine's own cache of
/// choices, and a corrupt one must not stop `brain status` from answering.
fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            log::warn!("{}: {e}; using defaults", path.display());
            T::default()
        }),
        Err(_) => T::default(),
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::General(format!("cannot create {}: {e}", dir.display())))?;
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| Error::General(format!("cannot encode {}: {e}", path.display())))?;
    atomic_write_text(path, &format!("{text}\n"), WriteOptions::default())
        .map_err(|e| Error::General(format!("cannot write {}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_files_read_as_defaults_and_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = BrainStore::at(dir.path());
        assert_eq!(store.config(), BrainConfig::default());
        assert_eq!(store.config().path, None, "no default vault folder");
        let config = BrainConfig {
            path: Some(dir.path().join("Vault")),
            paused: true,
            ..BrainConfig::default()
        };
        store.save_config(&config).unwrap();
        assert_eq!(store.config(), config);
        let state = store
            .update_state(|s| {
                s.failed_syncs = 2;
                s.error = Some(SyncFailure {
                    kind: ErrorKind::LfsQuota,
                    message: "full".into(),
                });
            })
            .unwrap();
        assert_eq!(store.state(), state);
        let text = std::fs::read_to_string(store.root().join("state.json")).unwrap();
        assert!(
            text.contains("\"lfs-quota\"") && text.contains("failedSyncs"),
            "{text}"
        );
    }

    #[test]
    fn the_chosen_sign_in_survives_forgetting_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let store = BrainStore::at(dir.path());
        store
            .save_config(&BrainConfig {
                path: Some(dir.path().join("Vault")),
                auth: Some("gh".into()),
                ..BrainConfig::default()
            })
            .unwrap();
        store.forget().unwrap();
        let config = store.config();
        assert_eq!(config.path, None);
        assert_eq!(config.chosen_way(), Some(super::super::auth::Way::Gh));
        let unknown = BrainConfig {
            auth: Some("sso".into()),
            ..BrainConfig::default()
        };
        assert_eq!(unknown.chosen_way(), None);
    }

    #[test]
    fn corrupt_file_reads_as_default() {
        let dir = tempfile::tempdir().unwrap();
        let store = BrainStore::at(dir.path());
        std::fs::create_dir_all(store.root()).unwrap();
        std::fs::write(store.root().join("config.json"), "{not json").unwrap();
        assert_eq!(store.config(), BrainConfig::default());
    }
}
