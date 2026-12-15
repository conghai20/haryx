//! `haryx brain status --json`: the contract the apps read
//! (`packages/contracts/haryx/brain-status.json`).

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::config::{BrainConfig, BrainState, SkippedAgent, SkippedFile, SyncFailure};
use super::connection;
use super::git::Git;
use super::obsidian::ObsidianState;
use super::stage::still_skipped;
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
    /// Files the last sync left out (too large, unreadable); still in the folder.
    pub skipped_files: Vec<SkippedFile>,
    /// Notion, mirroring the vault itself.
    pub connections: Connections,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connections {
    pub notion: ConnectionStatus,
}

/// One connection, as `connections.<service>` in the contract.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatus {
    /// The vault holds the connection's map.
    pub connected: bool,
    /// The Notion root page's name.
    pub root: Option<String>,
    /// The machine that runs it (synced `brain.<service>Machine`).
    pub machine: Option<String>,
    pub runs_here: bool,
    /// This machine holds the token (only needed where it runs).
    pub has_token: bool,
    /// `synced`, `importing`, `error`, `waiting` (runs elsewhere) or `off` (not connected).
    pub state: String,
    /// This machine's last step, or the map's (any runner's) when it runs elsewhere.
    pub last_sync_at: Option<String>,
    /// Notes mirrored.
    pub pages: usize,
    /// Notes HaryX writes to the vault but never sends back.
    pub pull_only: Vec<String>,
    pub error: Option<String>,
    /// Notion files the last step here could not copy into the vault.
    pub skipped_files: Vec<SkippedFile>,
}

/// What a connection's status reads besides the map: the runner and this machine's last step.
pub struct ConnectionInputs<'a> {
    pub service: connection::Service,
    pub machine: Option<String>,
    pub this_machine: &'a str,
    pub has_token: bool,
}

/// `connections.<service>`: read from the vault's map and this machine's `state.json`.
pub fn connection_status(
    vault: Option<&Path>,
    state: &BrainState,
    inputs: ConnectionInputs<'_>,
) -> ConnectionStatus {
    let off = || ConnectionStatus {
        state: "off".into(),
        ..ConnectionStatus::default()
    };
    let Some(map) = vault.and_then(|v| connection::Map::load(&inputs.service.map_path(v))) else {
        return off();
    };
    let runs_here = inputs.machine.as_deref() == Some(inputs.this_machine);
    let here = state.connections.get(inputs.service.as_str());
    let error = if runs_here {
        here.and_then(|h| h.error.clone())
    } else {
        None
    };
    let state_word = if !runs_here {
        "waiting"
    } else if error.is_some() || !inputs.has_token {
        "error"
    } else if map.importing {
        "importing"
    } else {
        "synced"
    };
    ConnectionStatus {
        connected: true,
        root: Some(map.root_title.clone()).filter(|t| !t.is_empty()),
        machine: inputs.machine,
        runs_here,
        has_token: inputs.has_token,
        state: state_word.into(),
        last_sync_at: if runs_here {
            here.and_then(|h| h.last_sync_at.clone())
        } else {
            map.checked_at.clone()
        },
        pages: map.notes(),
        pull_only: map.pull_only(),
        error: error.or_else(|| {
            (runs_here && !inputs.has_token)
                .then(|| format!("{} has no token on this machine", inputs.service.label()))
        }),
        skipped_files: here
            .filter(|_| runs_here)
            .map(|h| h.skipped_files.clone())
            .unwrap_or_default(),
    }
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
        skipped_files: Vec::new(),
        connections: Connections::default(),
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
    status.skipped_files = still_skipped(vault, &state.skipped_files);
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
