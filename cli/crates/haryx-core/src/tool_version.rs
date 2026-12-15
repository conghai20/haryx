//! The versions other tools report (`gemini --version`, `agy --version`, `codex --version`), remembered
//! per executable in `<store root>/cache/tool_versions.json`.
//!
//! Starting a tool just to ask its version is the costliest part of a `doctor` (Gemini CLI starts Node:
//! about a second of CPU), and the apps run the doctors each time a page opens. An entry is reused only
//! while the executable it was read from is unchanged — the same resolved path, modification time and
//! size, so an install, update or replacement reads again — and for at most [`MAX_AGE_S`]. A failed
//! read is never stored, so the next call retries it.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::fsutil::{WriteOptions, atomic_write_text};

const CACHE_FILENAME: &str = "tool_versions.json";
/// The longest an entry is trusted even when the executable looks unchanged.
const MAX_AGE_S: u64 = 24 * 60 * 60;

/// `read(bin)`, or the version last read from this same executable.
pub fn cached(bin: &Path, read: impl FnOnce(&Path) -> Option<String>) -> Option<String> {
    match crate::paths::store_root() {
        Ok(root) => cached_in(&root.join("cache").join(CACHE_FILENAME), bin, now_s(), read),
        Err(_) => read(bin),
    }
}

/// [`cached`] with an explicit cache file and clock.
pub fn cached_in(
    cache: &Path,
    bin: &Path,
    now: u64,
    read: impl FnOnce(&Path) -> Option<String>,
) -> Option<String> {
    let Some((key, stamp)) = identity(bin) else {
        return read(bin);
    };
    let mut entries = load(cache);
    if let Some(version) = entries.get(&key).and_then(|e| hit(e, &stamp, now)) {
        return Some(version);
    }
    let version = read(bin)?;
    entries.insert(
        key,
        json!({ "stamp": stamp, "at": now, "version": version }),
    );
    if let Err(e) = save(cache, entries) {
        log::debug!("could not remember the version of {}: {e}", bin.display());
    }
    Some(version)
}

/// The resolved path (the key) and what marks this build of it: modification time and size.
fn identity(bin: &Path) -> Option<(String, Value)> {
    let real: PathBuf = std::fs::canonicalize(bin).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let stamp = json!({ "modifiedNs": modified.as_nanos().to_string(), "len": meta.len() });
    Some((real.display().to_string(), stamp))
}

fn hit(entry: &Value, stamp: &Value, now: u64) -> Option<String> {
    let fresh = entry["at"]
        .as_u64()
        .is_some_and(|at| now.saturating_sub(at) < MAX_AGE_S);
    (fresh && &entry["stamp"] == stamp)
        .then(|| entry["version"].as_str().map(str::to_owned))
        .flatten()
}

fn load(cache: &Path) -> Map<String, Value> {
    std::fs::read_to_string(cache)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|v| match v {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default()
}

fn save(cache: &Path, entries: Map<String, Value>) -> std::io::Result<()> {
    if let Some(parent) = cache.parent() {
        std::fs::create_dir_all(parent)?;
    }
    atomic_write_text(
        cache,
        &Value::Object(entries).to_string(),
        WriteOptions::default(),
    )
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("tool");
        std::fs::write(&bin, "v1").unwrap();
        let cache = dir.path().join("cache").join(CACHE_FILENAME);
        (dir, bin, cache)
    }

    #[test]
    fn an_unchanged_executable_is_not_asked_again() {
        let (_dir, bin, cache) = setup();
        let calls = Cell::new(0);
        let read = |_: &Path| {
            calls.set(calls.get() + 1);
            Some("1.0.0".to_owned())
        };
        assert_eq!(cached_in(&cache, &bin, 100, read).as_deref(), Some("1.0.0"));
        assert_eq!(cached_in(&cache, &bin, 200, read).as_deref(), Some("1.0.0"));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_replaced_executable_is_read_again() {
        let (_dir, bin, cache) = setup();
        cached_in(&cache, &bin, 100, |_| Some("1.0.0".to_owned()));
        std::fs::write(&bin, "version two").unwrap();
        let got = cached_in(&cache, &bin, 101, |_| Some("2.0.0".to_owned()));
        assert_eq!(got.as_deref(), Some("2.0.0"));
    }

    #[test]
    fn an_old_entry_is_read_again() {
        let (_dir, bin, cache) = setup();
        cached_in(&cache, &bin, 100, |_| Some("1.0.0".to_owned()));
        let got = cached_in(&cache, &bin, 100 + MAX_AGE_S, |_| Some("1.0.1".to_owned()));
        assert_eq!(got.as_deref(), Some("1.0.1"));
    }

    #[test]
    fn a_failed_read_is_retried() {
        let (_dir, bin, cache) = setup();
        assert_eq!(cached_in(&cache, &bin, 100, |_| None), None);
        let got = cached_in(&cache, &bin, 101, |_| Some("1.0.0".to_owned()));
        assert_eq!(got.as_deref(), Some("1.0.0"));
    }

    #[test]
    fn a_corrupt_cache_is_ignored_and_replaced() {
        let (_dir, bin, cache) = setup();
        std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
        std::fs::write(&cache, "not json").unwrap();
        assert_eq!(
            cached_in(&cache, &bin, 100, |_| Some("1.0.0".to_owned())).as_deref(),
            Some("1.0.0")
        );
        assert_eq!(
            cached_in(&cache, &bin, 101, |_| None).as_deref(),
            Some("1.0.0")
        );
    }
}
