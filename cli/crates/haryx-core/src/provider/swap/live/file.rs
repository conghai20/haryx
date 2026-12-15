//! A sign-in kept in a file (Grok's `$GROK_HOME/auth.json`).
//!
//! Every read and write holds the tool's own lock file with an exclusive advisory lock, the same
//! lock the tool takes (`flock` on Unix, `LockFileEx` on Windows, through [`FileLock`], whose `fs4`
//! calls are the ones the `fs2` crate makes). A write is atomic (temp file + rename) at mode 0600,
//! and copies the replaced file to `<file>.haryx-previous` (0600) first.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::LiveStore;
use crate::error::{Error, Result};
use crate::fsutil::{self, WriteOptions};
use crate::locking::FileLock;
use crate::provider::gemini::read_or_empty;

/// How long HaryX waits for the tool to release its lock (a refresh takes a second or two).
const TOOL_LOCK_TIMEOUT: Duration = Duration::from_secs(15);
/// The suffix of the kept previous value.
pub const PREVIOUS_SUFFIX: &str = ".haryx-previous";

/// One live sign-in file, and the lock file the tool guards it with.
#[derive(Clone, Debug)]
pub struct LiveFile {
    path: PathBuf,
    lock: Option<PathBuf>,
    lock_timeout: Duration,
}

impl LiveFile {
    /// A file with no lock of its own.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        LiveFile {
            path: path.into(),
            lock: None,
            lock_timeout: TOOL_LOCK_TIMEOUT,
        }
    }

    /// Hold `lock` (the tool's lock file, e.g. `auth.json.lock`) around every access.
    pub fn locked_by(self, lock: impl Into<PathBuf>) -> Self {
        LiveFile {
            lock: Some(lock.into()),
            ..self
        }
    }

    /// Wait this long for the tool's lock (tests shorten it).
    pub fn with_lock_timeout(self, lock_timeout: Duration) -> Self {
        LiveFile {
            lock_timeout,
            ..self
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn previous_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(PREVIOUS_SUFFIX);
        PathBuf::from(name)
    }

    /// Hold the tool's lock for the duration of `f`.
    pub fn with_lock<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let _held = match &self.lock {
            Some(lock) => Some(FileLock::lock(lock, self.lock_timeout).map_err(|_| {
                Error::Lock(format!(
                    "{} is held by another program; try again in a moment",
                    lock.display()
                ))
            })?),
            None => None,
        };
        f()
    }

    /// Read, change and write the file under one hold of the tool's lock, keeping the replaced
    /// file beside it. `change` gets the current text and answers the new one (`None` removes the
    /// file); it runs before anything is written, so its error leaves the file untouched.
    pub fn update(
        &self,
        change: impl FnOnce(Option<&str>) -> Result<Option<String>>,
    ) -> Result<()> {
        self.with_lock(|| {
            let current = self.read_unlocked()?;
            let next = change(current.as_deref())?;
            self.keep_previous()?;
            match next {
                Some(text) => {
                    if let Some(dir) = self.path.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    fsutil::atomic_write_text(&self.path, &text, WriteOptions::default())?;
                }
                None => match std::fs::remove_file(&self.path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                },
            }
            Ok(())
        })
    }

    fn read_unlocked(&self) -> Result<Option<String>> {
        let text = read_or_empty(&self.path)?;
        Ok((!text.trim().is_empty()).then_some(text))
    }

    /// Copy the current file to the previous file, when there is one.
    fn keep_previous(&self) -> Result<()> {
        if let Some(old) = self.read_unlocked()? {
            fsutil::atomic_write_text(&self.previous_path(), &old, WriteOptions::default())?;
        }
        Ok(())
    }
}

impl LiveStore for LiveFile {
    fn read(&self) -> Result<Option<String>> {
        self.with_lock(|| self.read_unlocked())
    }

    fn write(&self, value: &str) -> Result<()> {
        self.with_lock(|| {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            self.keep_previous()?;
            fsutil::atomic_write_text(&self.path, value, WriteOptions::default())?;
            Ok(())
        })
    }

    fn clear(&self) -> Result<()> {
        self.with_lock(|| {
            self.keep_previous()?;
            match std::fs::remove_file(&self.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            }
        })
    }

    fn previous(&self) -> Result<Option<String>> {
        let text = read_or_empty(&self.previous_path())?;
        Ok((!text.is_empty()).then_some(text))
    }

    fn forget_previous(&self) -> Result<()> {
        match std::fs::remove_file(self.previous_path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn live(dir: &TempDir) -> LiveFile {
        LiveFile::new(dir.path().join("auth.json"))
            .locked_by(dir.path().join("auth.json.lock"))
            .with_lock_timeout(Duration::from_millis(200))
    }

    #[test]
    fn a_write_keeps_the_old_value_beside_it_until_forgotten() {
        let dir = TempDir::new().unwrap();
        let f = live(&dir);
        assert_eq!(f.read().unwrap(), None);
        f.write("one").unwrap();
        assert_eq!(f.previous().unwrap(), None, "nothing was replaced");
        f.write("two").unwrap();
        assert_eq!(f.read().unwrap().as_deref(), Some("two"));
        assert_eq!(f.previous().unwrap().as_deref(), Some("one"));
        f.forget_previous().unwrap();
        assert_eq!(f.previous().unwrap(), None);
        assert_eq!(
            f.previous_path(),
            dir.path().join("auth.json.haryx-previous")
        );
    }

    #[test]
    fn clear_removes_the_file_and_keeps_it_as_previous() {
        let dir = TempDir::new().unwrap();
        let f = live(&dir);
        f.clear().unwrap();
        f.write("one").unwrap();
        f.clear().unwrap();
        assert_eq!(f.read().unwrap(), None);
        assert_eq!(f.previous().unwrap().as_deref(), Some("one"));
    }

    #[cfg(unix)]
    #[test]
    fn the_file_and_its_previous_copy_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let f = live(&dir);
        f.write("one").unwrap();
        f.write("two").unwrap();
        for path in [f.path().to_path_buf(), f.previous_path()] {
            let mode = std::fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn a_write_waits_for_the_tools_lock_and_gives_up_when_it_is_held() {
        let dir = TempDir::new().unwrap();
        let f = live(&dir);
        f.write("one").unwrap();
        let held = FileLock::lock(dir.path().join("auth.json.lock"), Duration::from_secs(1));
        let held = held.unwrap();
        let err = f.write("two").unwrap_err();
        assert!(err.is_lock(), "{err}");
        assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "one");
        drop(held);
        f.write("two").unwrap();
        assert_eq!(f.read().unwrap().as_deref(), Some("two"));
    }
}
