//! Connections: an outside service mirrored into the vault (Notion: the vault itself, its root
//! page being the vault's root) and kept in step with it by HaryX, both ways (`.claude/plans/second-brain-connections-plan.md`).
//!
//! Each connection has a map, `<vault>/.haryx/<service>.json`, committed like any note so every
//! machine sees it and a new runner continues where the last one stopped. One machine runs a
//! connection (`machine` in the map); the others get its changes through git.
//!
//! The map keeps, for each remote item, the git blob of the note as both sides last agreed
//! (`hash`). That blob is in the vault's history, so it is the common ancestor of a three-way merge
//! when both sides changed, and comparing it with the note's blob now tells whether the vault
//! changed. No commit has to record its own id.

pub mod engine;
mod map;
pub mod names;
pub mod notion;
#[cfg(test)]
mod tests;
pub mod transport;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use engine::{Report, StepContext, step};
pub use map::{Kind, Map, MapItem};

/// The keychain labels of the connections' tokens (`brain::auth::TokenStore::labelled`).
pub const NOTION_TOKEN_LABEL: &str = "notion-token";

/// Where every connection map lives, inside the vault.
pub const MAP_DIR: &str = ".haryx";

/// Top-level vault names the vault-wide Notion connection leaves alone: HaryX's rules, files
/// (Notion's own go in `attachments/notion/`) and drawings.
/// A Notion page with one of these names gets a numbered name in the vault.
pub const VAULT_RESERVED: &[&str] = &["AGENTS.md", "attachments", "drawings", "_workflows"];

/// An Obsidian Excalidraw drawing: Markdown by name, but never sent to Notion.
const DRAWING_NOTE: &str = ".excalidraw.md";

/// Hours between full scans of the remote (finds items deleted there) and map heartbeats (tells the
/// other machines the runner is alive).
pub const FULL_SCAN_HOURS: i64 = 6;
/// A runner silent this long is reported on the other machines.
pub const SILENT_HOURS: i64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    Notion,
}

impl Service {
    pub const ALL: [Service; 1] = [Service::Notion];

    pub fn as_str(self) -> &'static str {
        match self {
            Service::Notion => "notion",
        }
    }

    pub fn parse(word: &str) -> Option<Service> {
        Service::ALL.into_iter().find(|s| s.as_str() == word)
    }

    /// The vault folder the connection mirrors: `""`, the vault itself (less `VAULT_RESERVED`).
    pub fn folder(self) -> &'static str {
        ""
    }

    /// The mirrored area in words.
    pub fn area(self) -> &'static str {
        "the vault"
    }

    /// A vault path (file or folder) inside the mirrored area: never under a dot folder, in a
    /// reserved area or a drawing.
    pub fn in_area(self, path: &str) -> bool {
        if path.is_empty() || path.split('/').any(|part| part.starts_with('.')) {
            return false;
        }
        let top = path.split('/').next().unwrap_or(path);
        !VAULT_RESERVED.contains(&top) && !path.ends_with(DRAWING_NOTE)
    }

    /// A note of this connection: in its area, with its extension.
    pub fn owns_note(self, path: &str) -> bool {
        path.ends_with(self.extension()) && self.in_area(path)
    }

    /// Git pathspecs for the mirrored area (staging, listing).
    pub fn pathspecs(self) -> Vec<String> {
        std::iter::once(".".to_owned())
            .chain(VAULT_RESERVED.iter().map(|r| format!(":(exclude){r}")))
            .chain(
                [".*", ".*/**", "**/.*/**", "**/*.excalidraw.md"]
                    .iter()
                    .map(|g| format!(":(exclude,glob){g}")),
            )
            .collect()
    }

    /// The file extension of its notes.
    pub fn extension(self) -> &'static str {
        ".md"
    }

    /// Name shown to people.
    pub fn label(self) -> &'static str {
        match self {
            Service::Notion => "Notion",
        }
    }

    pub fn map_path(self, vault: &Path) -> PathBuf {
        vault.join(MAP_DIR).join(format!("{}.json", self.as_str()))
    }
}

/// One item of the remote service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteItem {
    pub id: String,
    /// The remote parent: the root, a page, a database or a collection.
    pub parent: String,
    pub title: String,
    /// When it last changed there, as the service writes it (ISO 8601, compared as text).
    pub edited: String,
    pub kind: Kind,
}

/// A note's text as the service gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub text: String,
    /// The text could not hold everything (truncated, unknown blocks): never pushed back, since a
    /// full replace would drop what it could not hold.
    pub lossy: bool,
}

/// What a write left on the remote side.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written {
    /// The item's new edit time, when the service said.
    pub edited: Option<String>,
    /// The text the service now holds, when it said (it may normalise what was sent).
    pub text: Option<String>,
}

/// Where an item sits on the remote side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement<'a> {
    pub parent: &'a str,
    /// The parent is a Notion database: its children are rows.
    pub under_folder: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RemoteError {
    /// The token was refused: sign in again.
    #[error("{0}")]
    Auth(String),
    /// The root is gone or no longer shared with HaryX.
    #[error("{0}")]
    Root(String),
    /// This item is gone (already trashed, or no longer shared).
    #[error("{0}")]
    Gone(String),
    /// The request budget of this tick is spent; the rest waits for the next.
    #[error("request budget spent")]
    Budget,
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Other(String),
}

/// The service side of a connection. Implementations: `notion::NotionRemote`,
/// and a fake in the tests.
pub trait Remote {
    fn service(&self) -> Service;
    /// Items under the root edited at or after `since`; every item when `since` is `None`.
    fn changed(&mut self, map: &Map, since: Option<&str>) -> Result<Vec<RemoteItem>, RemoteError>;
    fn read(&mut self, id: &str, at: &Placement<'_>) -> Result<Content, RemoteError>;
    fn create(
        &mut self,
        at: &Placement<'_>,
        title: &str,
        kind: Kind,
        text: &str,
    ) -> Result<RemoteItem, RemoteError>;
    fn write(&mut self, id: &str, at: &Placement<'_>, text: &str) -> Result<Written, RemoteError>;
    fn rename(
        &mut self,
        id: &str,
        kind: Kind,
        at: &Placement<'_>,
        title: &str,
    ) -> Result<(), RemoteError>;
    fn move_to(&mut self, id: &str, at: &Placement<'_>) -> Result<(), RemoteError>;
    /// Into the service's trash, never deleted for good.
    fn trash(&mut self, id: &str, kind: Kind) -> Result<(), RemoteError>;
    /// Files the reads so far could not copy into the vault, emptying the list.
    fn take_skipped(&mut self) -> Vec<crate::brain::config::SkippedFile> {
        Vec::new()
    }
}

/// SHA-256 of a remote text, to tell a real remote change from a same-minute edit time.
pub fn text_hash(text: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
