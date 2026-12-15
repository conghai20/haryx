//! Skill folders: every child folder with a `SKILL.md`, hashed by content.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::env::AgentEnv;
use super::{FolderStats, Found, Kind, Status};
use crate::profile::catalog::ignored_child;
use crate::profile::walk::tree_hash;

/// The file that makes a folder a skill.
const SKILL_FILE: &str = "SKILL.md";
/// Folders a skill may carry that say nothing about the skill itself.
const SKIPPED_DIRS: &[&str] = &[".git", "node_modules"];
/// Files hashed per skill at most; a bigger folder is fingerprinted by its first files, in order.
const MAX_FILES: usize = 10_000;

/// A read skill folder: its hash, size and newest file.
type Hashed = Option<(String, FolderStats)>;

/// Hashes by real folder, so a skill several agents read is hashed once per [`super::read`].
#[derive(Default)]
pub(crate) struct HashCache(RefCell<BTreeMap<PathBuf, Hashed>>);

impl HashCache {
    fn hash(&self, real: &Path) -> Hashed {
        if let Some(hit) = self.0.borrow().get(real) {
            return hit.clone();
        }
        let hashed = folder_hash(real)
            .ok()
            .map(|(h, stats)| (format!("sha256:{h}"), stats));
        self.0
            .borrow_mut()
            .insert(real.to_path_buf(), hashed.clone());
        hashed
    }
}

/// A folder of skills and how the agent reaches it.
#[derive(Clone, Debug)]
pub struct Root {
    pub dir: PathBuf,
    pub via: String,
}

impl Root {
    pub fn new(dir: PathBuf, via: &str) -> Self {
        Root {
            dir,
            via: via.to_owned(),
        }
    }

    /// The agent's own folder.
    pub fn own(dir: PathBuf) -> Self {
        Root::new(dir, "own")
    }

    /// A folder other agents read too.
    pub fn shared(dir: PathBuf) -> Self {
        Root::new(dir, "shared")
    }

    /// Skills the agent ships with.
    pub fn builtin(dir: PathBuf) -> Self {
        Root::new(dir, "builtin")
    }
}

/// The skills in `root`, by name. A missing folder has none; a link to a skill that is gone is
/// listed as broken.
pub(crate) fn scan(root: &Root, env: &AgentEnv, cache: &HashCache) -> std::io::Result<Vec<Found>> {
    if !root.dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names: Vec<(String, PathBuf)> = std::fs::read_dir(&root.dir)?
        .filter_map(|e| e.ok())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| !name.starts_with('.'))
        .collect();
    names.sort();
    Ok(names
        .into_iter()
        .filter_map(|(name, path)| skill(name, &path, root, env, cache))
        .collect())
}

fn skill(
    name: String,
    path: &Path,
    root: &Root,
    env: &AgentEnv,
    cache: &HashCache,
) -> Option<Found> {
    let is_link = path.symlink_metadata().is_ok_and(|m| m.is_symlink());
    if is_link && !path.exists() {
        return Some(Found {
            kind: Kind::Skill,
            real: path.to_path_buf(),
            hash: None,
            source: env.tilde(path),
            via: root.via.clone(),
            status: Status::Broken,
            enabled: None,
            mcp: None,
            stats: None,
            name,
        });
    }
    if !path.join(SKILL_FILE).is_file() {
        return None;
    }
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let (hash, stats) = cache.hash(&real).unzip();
    // A folder that could not be read has no hash; say so rather than show it as fine.
    let status = if hash.is_some() {
        Status::Ok
    } else {
        Status::Broken
    };
    Some(Found {
        kind: Kind::Skill,
        source: env.tilde(&real_under_home(&real, path, env)),
        real,
        hash,
        via: root.via.clone(),
        status,
        enabled: None,
        mcp: None,
        stats,
        name,
    })
}

/// Hash of a skill folder: every file's relative path and content, in order. Symlinks are followed,
/// each real folder once (so a link back to a parent cannot loop); `.git` and `node_modules` are left
/// out; files are read in chunks, never whole. Also sums the hashed files' sizes and finds the
/// newest of them.
pub fn folder_hash(root: &Path) -> std::io::Result<(String, FolderStats)> {
    let mut parts = Vec::new();
    let mut visited = BTreeSet::new();
    let mut stats = FolderStats::default();
    hash_dir(root, "", &mut visited, &mut parts, &mut stats)?;
    Ok((tree_hash(parts), stats))
}

fn hash_dir(
    dir: &Path,
    prefix: &str,
    visited: &mut BTreeSet<PathBuf>,
    parts: &mut Vec<(String, String)>,
    stats: &mut FolderStats,
) -> std::io::Result<()> {
    if !visited.insert(std::fs::canonicalize(dir)?) {
        return Ok(());
    }
    let mut entries: Vec<(String, PathBuf)> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| !ignored_child(name) && !SKIPPED_DIRS.contains(&name.as_str()))
        .collect();
    entries.sort();
    for (name, path) in entries {
        if parts.len() >= MAX_FILES {
            break;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        // Follows symlinks; a dangling one is skipped.
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            hash_dir(&path, &rel, visited, parts, stats)?;
        } else if meta.is_file() {
            parts.push((rel, file_hash(&path)?));
            stats.bytes += meta.len();
            let modified = meta.modified().ok().and_then(unix_seconds);
            stats.modified = stats.modified.max(modified);
        }
    }
    Ok(())
}

fn unix_seconds(t: std::time::SystemTime) -> Option<i64> {
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(secs).ok()
}

fn file_hash(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The canonical path, unless canonicalising moved it out from under a home folder that is itself a
/// symlink (macOS `/var` → `/private/var`); then the path as found.
fn real_under_home(real: &Path, found: &Path, env: &AgentEnv) -> PathBuf {
    let home = std::fs::canonicalize(&env.home).unwrap_or_else(|_| env.home.clone());
    match real.strip_prefix(&home) {
        Ok(rest) => env.home.join(rest),
        Err(_) if real.starts_with(&env.home) => real.to_path_buf(),
        Err(_) => found.to_path_buf(),
    }
}

/// Skill name → the repository `npx skills` installed it from (`~/.agents/.skill-lock.json`).
pub(crate) fn lock_origins(env: &AgentEnv) -> BTreeMap<String, String> {
    let path = env.home.join(".agents").join(".skill-lock.json");
    let Some(doc) = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return BTreeMap::new();
    };
    doc.get("skills")
        .and_then(Value::as_object)
        .map(|skills| {
            skills
                .iter()
                .filter_map(|(name, s)| {
                    let source = s.get("source").and_then(Value::as_str)?;
                    Some((name.clone(), source.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_ignores_git_and_node_modules() {
        let a = tempfile::TempDir::new().unwrap();
        let b = tempfile::TempDir::new().unwrap();
        for d in [a.path(), b.path()] {
            std::fs::write(d.join("SKILL.md"), "x").unwrap();
        }
        std::fs::create_dir_all(b.path().join(".git")).unwrap();
        std::fs::write(b.path().join(".git/HEAD"), "ref").unwrap();
        std::fs::create_dir_all(b.path().join("node_modules/p")).unwrap();
        std::fs::write(b.path().join("node_modules/p/i.js"), "1").unwrap();
        assert_eq!(
            folder_hash(a.path()).unwrap(),
            folder_hash(b.path()).unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_back_to_a_parent_does_not_loop() {
        let d = tempfile::TempDir::new().unwrap();
        std::fs::write(d.path().join("SKILL.md"), "x").unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::os::unix::fs::symlink(d.path(), d.path().join("sub/up")).unwrap();
        std::os::unix::fs::symlink(d.path(), d.path().join("sub/up2")).unwrap();
        assert!(folder_hash(d.path()).is_ok());
    }
}
