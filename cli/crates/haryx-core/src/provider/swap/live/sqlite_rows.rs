//! A sign-in kept as rows of a key/value table in another tool's SQLite database (kiro-cli's
//! `auth_kv`).
//!
//! The live value is a JSON object of the rows HaryX moves, `{key: value}`, holding only the keys
//! that are present; reading none of them is "signed out". A write replaces exactly those keys in
//! one `BEGIN IMMEDIATE` transaction (so a running tool's own compare-and-swap refresh either sees
//! all of the old sign-in or all of the new one), and never creates the database: a tool that is
//! not installed has nothing to switch. The replaced value is copied to `<db>.haryx-previous`
//! (0600) first, as the file store does.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde_json::{Map, Value};

use super::LiveStore;
use super::file::PREVIOUS_SUFFIX;
use crate::error::{Error, Result};
use crate::fsutil::{self, WriteOptions};
use crate::provider::gemini::read_or_empty;

/// How long a write waits for the tool to finish its own transaction.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Rows `keys` of `table` (columns `key`, `value`) in the database at `path`.
#[derive(Clone, Debug)]
pub struct LiveSqliteRows {
    path: PathBuf,
    table: &'static str,
    keys: &'static [&'static str],
}

impl LiveSqliteRows {
    /// `table` and `keys` are HaryX's constants, never user input: they are put in the SQL text.
    pub fn new(
        path: impl Into<PathBuf>,
        table: &'static str,
        keys: &'static [&'static str],
    ) -> Self {
        debug_assert!(table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        LiveSqliteRows {
            path: path.into(),
            table,
            keys,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn previous_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(PREVIOUS_SUFFIX);
        PathBuf::from(name)
    }

    /// The database, opened for reading and writing but never created.
    fn open(&self) -> Result<Option<Connection>> {
        if !self.path.is_file() {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| self.error("open", &e))?;
        conn.busy_timeout(BUSY_TIMEOUT)
            .map_err(|e| self.error("open", &e))?;
        Ok(Some(conn))
    }

    /// A database error in words, naming the file and never a value.
    fn error(&self, what: &str, e: &rusqlite::Error) -> Error {
        let why = match e {
            rusqlite::Error::SqliteFailure(f, _) => format!("{:?}", f.code),
            other => other.to_string(),
        };
        Error::CredentialWrite(format!("could not {what} {} ({why})", self.path.display()))
    }

    fn read_rows(&self, conn: &Connection) -> Result<Option<String>> {
        let sql = format!("SELECT value FROM {} WHERE key = ?1", self.table);
        let mut rows = Map::new();
        for key in self.keys {
            let value: Option<String> = conn
                .query_row(&sql, [key], |r| r.get(0))
                .optional()
                .map_err(|e| self.error("read", &e))?;
            if let Some(v) = value.filter(|v| !v.trim().is_empty()) {
                rows.insert((*key).to_owned(), Value::String(v));
            }
        }
        Ok((!rows.is_empty()).then(|| Value::Object(rows).to_string()))
    }

    /// Replace the rows with `value` (`None` deletes them) in one transaction, keeping the old
    /// rows as the previous value.
    fn replace(&self, value: Option<&str>) -> Result<()> {
        let rows = value.map(parse_rows).transpose()?;
        let Some(mut conn) = self.open()? else {
            return match rows {
                Some(_) => Err(Error::CredentialWrite(format!(
                    "{} does not exist; start the tool once, then switch again",
                    self.path.display()
                ))),
                None => Ok(()),
            };
        };
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| self.error("lock", &e))?;
        if let Some(old) = self.read_rows(&tx)? {
            fsutil::atomic_write_text(&self.previous_path(), &old, WriteOptions::default())?;
        }
        let delete = format!("DELETE FROM {} WHERE key = ?1", self.table);
        for key in self.keys {
            tx.execute(&delete, [key])
                .map_err(|e| self.error("write", &e))?;
        }
        let insert = format!("INSERT INTO {} (key, value) VALUES (?1, ?2)", self.table);
        for (key, v) in rows.iter().flatten() {
            tx.execute(&insert, [key.as_str(), v.as_str()])
                .map_err(|e| self.error("write", &e))?;
        }
        tx.commit().map_err(|e| self.error("write", &e))
    }
}

/// The `{key: value}` object a live value is, keeping only string values.
fn parse_rows(text: &str) -> Result<Vec<(String, String)>> {
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else {
        return Err(Error::Validation("not a set of sign-in rows".into()));
    };
    map.into_iter()
        .map(|(k, v)| match v {
            Value::String(s) => Ok((k, s)),
            _ => Err(Error::Validation("a sign-in row that is not text".into())),
        })
        .collect()
}

impl LiveStore for LiveSqliteRows {
    fn read(&self) -> Result<Option<String>> {
        match self.open()? {
            Some(mut conn) => {
                // One read transaction: every row from the same moment, never half a refresh.
                let tx = conn.transaction().map_err(|e| self.error("read", &e))?;
                self.read_rows(&tx)
            }
            None => Ok(None),
        }
    }

    fn write(&self, value: &str) -> Result<()> {
        let rows = parse_rows(value)?;
        if let Some((key, _)) = rows.iter().find(|(k, _)| !self.keys.contains(&k.as_str())) {
            return Err(Error::Validation(format!(
                "HaryX does not write the {key} row"
            )));
        }
        self.replace(Some(value))
    }

    fn clear(&self) -> Result<()> {
        self.replace(None)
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

    const KEYS: &[&str] = &["tool:token", "tool:registration"];

    fn db(dir: &TempDir) -> LiveSqliteRows {
        let path = dir.path().join("data.sqlite3");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE auth_kv (key TEXT PRIMARY KEY, value TEXT);
             INSERT INTO auth_kv VALUES ('tool:other', 'kept');",
        )
        .unwrap();
        LiveSqliteRows::new(path, "auth_kv", KEYS)
    }

    fn row(store: &LiveSqliteRows, key: &str) -> Option<String> {
        Connection::open(store.path())
            .unwrap()
            .query_row("SELECT value FROM auth_kv WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .unwrap()
    }

    #[test]
    fn rows_round_trip_and_other_rows_are_never_touched() {
        let dir = TempDir::new().unwrap();
        let s = db(&dir);
        assert_eq!(s.read().unwrap(), None);
        s.write(r#"{"tool:token":"a"}"#).unwrap();
        assert_eq!(s.read().unwrap().as_deref(), Some(r#"{"tool:token":"a"}"#));
        s.write(r#"{"tool:registration":"r","tool:token":"b"}"#)
            .unwrap();
        assert_eq!(
            s.previous().unwrap().as_deref(),
            Some(r#"{"tool:token":"a"}"#)
        );
        s.write(r#"{"tool:token":"c"}"#).unwrap();
        assert_eq!(
            row(&s, "tool:registration"),
            None,
            "a key the value lacks goes"
        );
        assert_eq!(row(&s, "tool:token").as_deref(), Some("c"));
        s.clear().unwrap();
        assert_eq!(s.read().unwrap(), None);
        assert_eq!(row(&s, "tool:other").as_deref(), Some("kept"));
        s.forget_previous().unwrap();
        assert_eq!(s.previous().unwrap(), None);
    }

    #[test]
    fn a_missing_database_reads_as_signed_out_and_is_never_created() {
        let dir = TempDir::new().unwrap();
        let s = LiveSqliteRows::new(dir.path().join("none.sqlite3"), "auth_kv", KEYS);
        assert_eq!(s.read().unwrap(), None);
        s.clear().unwrap();
        assert!(s.write(r#"{"tool:token":"a"}"#).is_err());
        assert!(!s.path().exists());
    }

    #[test]
    fn foreign_keys_and_non_text_values_are_refused_before_anything_changes() {
        let dir = TempDir::new().unwrap();
        let s = db(&dir);
        s.write(r#"{"tool:token":"a"}"#).unwrap();
        assert!(s.write(r#"{"tool:other":"x"}"#).is_err());
        assert!(s.write(r#"{"tool:token":1}"#).is_err());
        assert!(s.write("not json").is_err());
        assert_eq!(row(&s, "tool:token").as_deref(), Some("a"));
        assert_eq!(row(&s, "tool:other").as_deref(), Some("kept"));
    }

    #[test]
    fn a_write_waits_for_the_tools_transaction_then_gives_up() {
        let dir = TempDir::new().unwrap();
        let s = db(&dir);
        let mut held = Connection::open(s.path()).unwrap();
        let tx = held
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let quick = s.clone();
        let started = std::time::Instant::now();
        let err = std::thread::spawn(move || quick.write(r#"{"tool:token":"a"}"#))
            .join()
            .unwrap()
            .unwrap_err();
        assert!(started.elapsed() >= Duration::from_secs(4), "{err}");
        assert!(!err.to_string().contains("\"a\""), "never a value: {err}");
        drop(tx);
        s.write(r#"{"tool:token":"a"}"#).unwrap();
    }
}
