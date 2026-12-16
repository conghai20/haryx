//! The live stores a tool keeps its sign-in in, behind one small trait an adapter composes.
//!
//! - [`file::LiveFile`]: a file (Grok's `auth.json`), written atomically at 0600 while holding the
//!   tool's own lock file.
//! - [`keychain::LiveKeychain`]: an OS keychain item (Copilot, Zed): macOS generic or internet
//!   passwords, Windows Credential Manager generic credentials, Linux Secret Service items.
//! - [`sqlite_rows::LiveSqliteRows`]: rows of a key/value table in the tool's SQLite database
//!   (kiro-cli's `auth_kv`), replaced in one transaction.
//!
//! Every store keeps the value it replaced beside it (a `.haryx-previous` file, or a HaryX-owned
//! keychain item) until [`LiveStore::forget_previous`], so a sign-in the tool had not yet written
//! back is never lost between a swap and the tool starting on the new one.

pub mod file;
pub mod keychain;
pub mod sqlite_rows;

use crate::error::Result;

/// One live sign-in value, as text.
pub trait LiveStore: Send + Sync {
    /// The value now, `None` when there is none.
    fn read(&self) -> Result<Option<String>>;
    /// Replace the value, keeping the old one as the previous value.
    fn write(&self, value: &str) -> Result<()>;
    /// Remove the value, keeping the old one as the previous value. Absent is fine.
    fn clear(&self) -> Result<()>;
    /// The value kept by the last [`LiveStore::write`] or [`LiveStore::clear`].
    fn previous(&self) -> Result<Option<String>>;
    /// Drop the kept previous value.
    fn forget_previous(&self) -> Result<()>;
}

/// An in-memory live store for tests, with an injectable write failure.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct MemoryLive {
    pub value: std::sync::Mutex<Option<String>>,
    pub previous: std::sync::Mutex<Option<String>>,
    pub fail_writes: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
impl MemoryLive {
    pub fn get(&self) -> Option<String> {
        self.value.lock().unwrap().clone()
    }

    fn replace(&self, value: Option<String>) -> Result<()> {
        use std::sync::atomic::Ordering;
        if self.fail_writes.load(Ordering::SeqCst) && value.is_some() {
            return Err(crate::error::Error::CredentialWrite(
                "the live store refused the write".into(),
            ));
        }
        let old = std::mem::replace(&mut *self.value.lock().unwrap(), value);
        if old.is_some() {
            *self.previous.lock().unwrap() = old;
        }
        Ok(())
    }
}

#[cfg(test)]
impl LiveStore for MemoryLive {
    fn read(&self) -> Result<Option<String>> {
        Ok(self.get())
    }

    fn write(&self, value: &str) -> Result<()> {
        self.replace(Some(value.to_owned()))
    }

    fn clear(&self) -> Result<()> {
        self.replace(None)
    }

    fn previous(&self) -> Result<Option<String>> {
        Ok(self.previous.lock().unwrap().clone())
    }

    fn forget_previous(&self) -> Result<()> {
        *self.previous.lock().unwrap() = None;
        Ok(())
    }
}
