//! `haryx brain status --json`: the contract the apps read
//! (`packages/contracts/haryx/brain-status.json`).

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::config::{BrainConfig, BrainState, SkippedAgent, SyncFailure};
use super::git::Git;
use super::obsidian::ObsidianState;
use super::sync::{count, is_syncing, with_markers};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Synced,
    Syncing,
    Conflict,
    Paused,
    Error,
    NotConfigured,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainStatus {
    /// A vault folder is set up on this machine.
    pub configured: bool,
    pub path: Option<String>,
    /// The synced `brain.repo`: set on a machine that is not configured yet means "offer the setup".
    pub repo: Option<String>,
    pub branch: String,
    pub state: State,
    pub last_sync_at: Option<String>,
    pub ahead: u64,
    pub behind: u64,
    pub conflicts: Vec<String>,
    /// When the current conflict began: pushes have been held since then.
    pub conflict_since: Option<String>,
    /// `wecoap`, `gh`, `token` or `none`.
    pub auth: String,
    /// `on` or `off`.
    pub schedule: String,
    pub agents_linked: Vec<String>,
    pub agents_skipped: Vec<SkippedAgent>,
    pub lfs_bytes: u64,
    pub obsidian: ObsidianState,
    pub failed_syncs: u32,
    pub error: Option<SyncFailure>,
}

/// What status reads besides the store: the synced repository, the auth guess, the scheduler and
/// Obsidian. Passed in so the module stays testable without a machine.
pub struct Inputs<'a> {
    pub config: &'a BrainConfig,
    pub state: &'a BrainState,
    pub repo: Option<String>,
    pub auth: String,
    pub schedule_installed: bool,
    pub obsidian: ObsidianState,
}

pub fn status(inputs: Inputs<'_>) -> BrainStatus {
    let Inputs {
        config,
        state,
        repo,
        auth,
        schedule_installed,
        obsidian,
    } = inputs;
    let vault = config.path.as_deref().filter(|p| p.join(".git").is_dir());
    let mut status = BrainStatus {
        configured: vault.is_some(),
        path: vault.map(|p| p.to_string_lossy().into_owned()),
        repo,
        branch: config.branch.clone(),
        state: State::NotConfigured,
        last_sync_at: state.last_sync_at.clone(),
        ahead: 0,
        behind: 0,
        conflicts: Vec::new(),
        conflict_since: None,
        auth,
        schedule: if schedule_installed { "on" } else { "off" }.into(),
        agents_linked: state.agents_linked.clone(),
        agents_skipped: state.agents_skipped.clone(),
        lfs_bytes: 0,
        obsidian,
        failed_syncs: state.failed_syncs,
        error: state.error.clone(),
    };
    let Some(vault) = vault else {
        return status;
    };
    let git = Git::at(vault);
    if let Some(origin) = git.config("remote.origin.url") {
        status.repo = Some(origin);
    }
    let remote = format!("origin/{}", config.branch);
    status.ahead = count(&git, &format!("{remote}..HEAD"));
    status.behind = count(&git, &format!("HEAD..{remote}"));
    status.conflicts = with_markers(vault, &state.conflicts);
    if !status.conflicts.is_empty() {
        status.conflict_since = state.conflict_since.clone();
    }
    status.lfs_bytes = dir_size(&vault.join(".git").join("lfs").join("objects"));
    status.state = if is_syncing(vault) {
        State::Syncing
    } else if !status.conflicts.is_empty() {
        State::Conflict
    } else if config.paused {
        State::Paused
    } else if state.error.is_some() {
        State::Error
    } else {
        State::Synced
    };
    status
}

/// Bytes under `dir`, without following links.
fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../packages/contracts/haryx/brain-status.json");
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn fixture_round_trips() {
        let text = fixture();
        let status: BrainStatus = serde_json::from_str(&text).unwrap();
        assert_eq!(status.state, State::Conflict);
        assert_eq!(status.obsidian, ObsidianState::Registered);
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            serde_json::from_str::<Value>(&text).unwrap()
        );
    }

    #[test]
    fn not_configured_keeps_the_synced_repo_to_offer() {
        let config = BrainConfig::default();
        let state = BrainState::default();
        let s = status(Inputs {
            config: &config,
            state: &state,
            repo: Some("https://github.com/a/b.git".into()),
            auth: "none".into(),
            schedule_installed: false,
            obsidian: ObsidianState::NotInstalled,
        });
        assert!(!s.configured);
        assert_eq!(s.state, State::NotConfigured);
        assert_eq!(s.repo.as_deref(), Some("https://github.com/a/b.git"));
        assert_eq!(s.path, None);
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["state"], "not-configured");
        assert_eq!(json["obsidian"], "not-installed");
    }
}
