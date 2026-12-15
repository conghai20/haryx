//! `<vault>/.haryx/<service>.json`: what the vault and the service last agreed on.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::fsutil::{WriteOptions, atomic_write_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A note in the vault: a Notion page or database row.
    #[default]
    Note,
    /// A folder only: a Notion database (or a page made for a vault folder).
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MapItem {
    /// Vault path, `/`-separated: the note's file, or the folder.
    pub path: String,
    pub kind: Kind,
    /// The remote parent id (the root for top-level items).
    pub parent: String,
    pub title: String,
    /// The remote edit time last seen.
    pub edited: String,
    /// When HaryX last read the remote text (its edit times may be rounded to the minute).
    pub seen: String,
    /// The git blob of the note as both sides last agreed (empty for folders).
    pub hash: String,
    /// SHA-256 of the remote text last seen.
    pub remote_hash: String,
    /// The remote text could not hold everything: pulled, never pushed.
    pub pull_only: bool,
    /// A folder that is a Notion database (its children are rows). A folder that is not is a
    /// page standing for a vault folder with no note of its own.
    pub database: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Map {
    /// The remote root: a Notion page id.
    pub root: String,
    pub root_title: String,
    /// The machine that runs the connection.
    pub machine: String,
    /// Remote edits before this were all taken in.
    pub cursor: Option<String>,
    /// The runner's last step that wrote the map (at least every few hours).
    pub checked_at: Option<String>,
    /// The last full scan of the remote.
    pub scanned_at: Option<String>,
    /// The first pull is not finished.
    pub importing: bool,
    pub items: BTreeMap<String, MapItem>,
}

impl Map {
    pub fn new(root: &str, root_title: &str, machine: &str) -> Self {
        Map {
            root: root.to_owned(),
            root_title: root_title.to_owned(),
            machine: machine.to_owned(),
            importing: true,
            ..Map::default()
        }
    }

    /// `None` when the file is missing or unreadable (not connected).
    pub fn load(path: &Path) -> Option<Map> {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        text.push('\n');
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        atomic_write_text(path, &text, WriteOptions::default())
            .map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// The item whose note is at `path`, or whose folder is `path`.
    pub fn by_path(&self, path: &str) -> Option<(&String, &MapItem)> {
        self.items.iter().find(|(_, item)| item.path == path)
    }

    /// The vault folder that holds an item's children: the folder itself, or a note's path
    /// without its extension (`Projects/A.md` → `Projects/A`).
    pub fn children_dir(&self, id: &str, folder: &str, ext: &str) -> Option<String> {
        if id == self.root {
            return Some(folder.to_owned());
        }
        let item = self.items.get(id)?;
        Some(match item.kind {
            Kind::Folder => item.path.clone(),
            Kind::Note => item.path.strip_suffix(ext).unwrap_or(&item.path).to_owned(),
        })
    }

    /// The remote parent for a vault folder: the root for the connection's own folder, else the
    /// folder item or the note whose children live there.
    pub fn parent_for_dir(&self, dir: &str, folder: &str, ext: &str) -> Option<(String, bool)> {
        if dir == folder {
            return Some((self.root.clone(), false));
        }
        self.items.iter().find_map(|(id, item)| {
            let matches = match item.kind {
                Kind::Folder => item.path == dir,
                Kind::Note => item.path.strip_suffix(ext) == Some(dir),
            };
            matches.then(|| (id.clone(), item.database))
        })
    }

    /// Paths of the notes that are never pushed back.
    pub fn pull_only(&self) -> Vec<String> {
        self.items
            .values()
            .filter(|i| i.pull_only)
            .map(|i| i.path.clone())
            .collect()
    }

    pub fn notes(&self) -> usize {
        self.items.values().filter(|i| i.kind == Kind::Note).count()
    }
}
