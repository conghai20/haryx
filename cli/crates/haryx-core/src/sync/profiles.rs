//! Setup profiles carried between machines: `haryx sync profile push|pull|list`.
//!
//! A profile travels as its export file (secrets redacted, no history, no credentials), encrypted
//! whole to the sync key, as the API's profile file `/profiles/<HMAC of the name>` (the API scopes
//! it to the caller). Names live only in the encrypted `profiles` index row. A pull hands back the file for
//! `ai profile import`; applying it stays the explicit `ai profile apply`.

use std::time::Duration;

use serde_json::{Value, json};

use super::crypto::SyncKey;
use super::merge::Values;
use std::path::Path;

use super::remote::{Api, Method, Row, encode};
use super::{Context, KIND_PROFILES, Opened, SyncError, open, require_key, write_row};
use crate::account::AccountError;
use crate::oauth::http::{self, FetchError};

/// Profiles one account may keep on the server.
pub const MAX_PROFILES: usize = 3;
/// Largest encrypted profile file; the API enforces the same limit.
pub const MAX_BYTES: u64 = 1024 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);
/// One part's upload (up to 64 MB) and a whole download.
const PART_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(2 * 60 * 60);

/// Where the encrypted files live. Names are object keys (lowercase hex).
pub trait Objects {
    /// Uploads the (encrypted) file at `path` as `name`, replacing one of that name.
    fn put_file(&self, name: &str, path: &Path) -> Result<(), SyncError>;
    /// Downloads `name` into `dest`. `false`: there is no such file.
    fn get_file(&self, name: &str, dest: &Path) -> Result<bool, SyncError>;
    fn delete(&self, name: &str) -> Result<(), SyncError>;
    /// The names of every file this user has.
    fn list(&self) -> Result<Vec<String>, SyncError>;
}

fn object_path(name: &str) -> String {
    format!("/profiles/{}", encode(name))
}

fn bad_response() -> SyncError {
    SyncError::Server("unexpected profiles response".into())
}

fn transfer_error(e: FetchError) -> SyncError {
    SyncError::Account(AccountError::Network(format!("profile transfer: {e}")))
}

impl Api {
    fn post_json(
        &self,
        path: &str,
        body: &Value,
        expected: &[u16],
    ) -> Result<Option<Value>, SyncError> {
        let headers = [("content-type", "application/json")];
        let resp = self.call(
            Method::Post,
            path,
            &headers,
            body.to_string().as_bytes(),
            TIMEOUT,
            expected,
        )?;
        resp.map(|r| r.json().map_err(|_| bad_response()))
            .transpose()
    }

    /// The parts of `path`'s upload: each signed for its exact size by the API, then sent straight
    /// to the store. Returns the parts as `complete` wants them.
    fn upload_parts(
        &self,
        base: &str,
        id: &str,
        part_size: u64,
        path: &Path,
    ) -> Result<Value, SyncError> {
        let local =
            |e: std::io::Error| SyncError::Local(format!("could not read the profile file: {e}"));
        let mut file = std::fs::File::open(path).map_err(local)?;
        let mut parts = Vec::new();
        let mut buf = vec![0u8; part_size as usize];
        for number in 1.. {
            let n = read_full(&mut file, &mut buf).map_err(local)?;
            if n == 0 && number > 1 {
                break;
            }
            let signed = self
                .post_json(
                    &format!("{base}/uploads/{}/parts/{number}", encode(id)),
                    &json!({"size": n}),
                    &[],
                )?
                .ok_or_else(bad_response)?;
            let url = signed
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(bad_response)?;
            let resp = http::put(url, &[], &buf[..n], PART_TIMEOUT).map_err(transfer_error)?;
            let etag = resp
                .headers
                .get("etag")
                .ok_or_else(bad_response)?
                .to_owned();
            parts.push(json!({"number": number, "etag": etag}));
            if n < buf.len() {
                break;
            }
        }
        Ok(Value::Array(parts))
    }
}

/// Reads until `buf` is full or the file ends.
fn read_full(file: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    use std::io::Read;
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// The API's `/profiles`: files go up in parts and come down straight from the object store, with
/// URLs the API signs.
impl Objects for Api {
    fn put_file(&self, name: &str, path: &Path) -> Result<(), SyncError> {
        let base = object_path(name);
        let start = self
            .post_json(&format!("{base}/uploads"), &json!({}), &[])?
            .ok_or_else(bad_response)?;
        let id = start
            .get("uploadId")
            .and_then(Value::as_str)
            .ok_or_else(bad_response)?;
        let part_size = start
            .get("partSize")
            .and_then(Value::as_u64)
            .filter(|&s| s > 0)
            .ok_or_else(bad_response)?;
        let done = self
            .upload_parts(&base, id, part_size, path)
            .and_then(|parts| {
                self.post_json(
                    &format!("{base}/uploads/{}/complete", encode(id)),
                    &json!({"parts": parts}),
                    &[],
                )
            });
        if done.is_err() {
            // Leave no parts behind; the error that matters is the upload's.
            let _ = self.call(
                Method::Delete,
                &format!("{base}/uploads/{}", encode(id)),
                &[],
                &[],
                TIMEOUT,
                &[404],
            );
        }
        done.map(drop)
    }

    fn get_file(&self, name: &str, dest: &Path) -> Result<bool, SyncError> {
        let Some(resp) = self.call(
            Method::Get,
            &format!("{}/url", object_path(name)),
            &[],
            &[],
            TIMEOUT,
            &[404],
        )?
        else {
            return Ok(false);
        };
        let value = resp.json().map_err(|_| bad_response())?;
        let url = value
            .get("url")
            .and_then(Value::as_str)
            .ok_or_else(bad_response)?;
        http::download_to(url, dest, DOWNLOAD_TIMEOUT).map_err(transfer_error)?;
        Ok(true)
    }

    fn delete(&self, name: &str) -> Result<(), SyncError> {
        self.call(Method::Delete, &object_path(name), &[], &[], TIMEOUT, &[])
            .map(drop)
    }

    fn list(&self) -> Result<Vec<String>, SyncError> {
        let resp = self
            .call(Method::Get, "/profiles", &[], &[], TIMEOUT, &[])?
            .ok_or_else(bad_response)?;
        let value = resp.json().map_err(|_| bad_response())?;
        value
            .as_array()
            .ok_or_else(bad_response)?
            .iter()
            .map(|p| {
                p.get("name")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(bad_response)
            })
            .collect()
    }
}

/// Objects in memory, for tests.
#[derive(Default)]
pub struct MemoryObjects {
    pub files: std::sync::Mutex<std::collections::BTreeMap<String, Vec<u8>>>,
}

impl Objects for MemoryObjects {
    fn put_file(&self, name: &str, path: &Path) -> Result<(), SyncError> {
        let bytes = std::fs::read(path).map_err(|e| SyncError::Local(e.to_string()))?;
        self.files
            .lock()
            .expect("files lock")
            .insert(name.to_owned(), bytes);
        Ok(())
    }

    fn get_file(&self, name: &str, dest: &Path) -> Result<bool, SyncError> {
        let Some(bytes) = self.files.lock().expect("files lock").get(name).cloned() else {
            return Ok(false);
        };
        std::fs::write(dest, bytes).map_err(|e| SyncError::Local(e.to_string()))?;
        Ok(true)
    }

    fn delete(&self, name: &str) -> Result<(), SyncError> {
        self.files.lock().expect("files lock").remove(name);
        Ok(())
    }

    fn list(&self) -> Result<Vec<String>, SyncError> {
        Ok(self
            .files
            .lock()
            .expect("files lock")
            .keys()
            .cloned()
            .collect())
    }
}

/// A profile on the server.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub bytes: u64,
    /// Unix seconds.
    pub pushed_at: i64,
}

fn object_name(key: &SyncKey, name: &str) -> String {
    key.row_key(&format!("profile:{name}"))
}

/// The index row and its entries, by object key. An index that does not open reads as empty, and
/// the next push replaces it.
fn index(ctx: &Context<'_>, key: &SyncKey) -> Result<(Option<Row>, Values), SyncError> {
    let row = ctx
        .remote
        .list()?
        .into_iter()
        .find(|r| r.kind == KIND_PROFILES && r.key.is_empty());
    let values = match row.as_ref().map(|row| open(key, row)) {
        Some(Opened::Doc(doc)) => doc.values,
        _ => Values::new(),
    };
    Ok((row, values))
}

/// What is encrypted for profile `name` ahead of the file: a header naming it, so the server
/// cannot hand back one profile's file as another's.
fn header(name: &str) -> Vec<u8> {
    format!("haryx-profile:{name}\n").into_bytes()
}

/// `<path>.age`: the encrypted copy next to a work file (same private folder).
fn cipher_path(path: &Path) -> std::path::PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".age");
    p.into()
}

fn entries(values: &Values) -> Vec<Entry> {
    let mut list: Vec<Entry> = values
        .values()
        .filter_map(|v| {
            Some(Entry {
                name: v.get("name")?.as_str()?.to_owned(),
                bytes: v.get("bytes")?.as_u64()?,
                pushed_at: v.get("pushedAt")?.as_i64()?,
            })
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// Write the index, at the version it was read. `false`: another machine changed it first.
fn save_index(
    ctx: &Context<'_>,
    key: &SyncKey,
    row: Option<&Row>,
    values: Values,
) -> Result<bool, SyncError> {
    let current = row.map(|r| r.version);
    Ok(write_row(ctx, key, KIND_PROFILES, "", values, ctx.now, current)?.is_some())
}

pub fn list(ctx: &Context<'_>) -> Result<Vec<Entry>, SyncError> {
    let key = require_key(ctx)?;
    Ok(entries(&index(ctx, &key)?.1))
}

/// Upload the export file at `file` as profile `name`, replacing an earlier one of that name. It is
/// encrypted to the sync key into a file beside it, which is removed afterwards.
pub fn push(ctx: &Context<'_>, name: &str, file: &Path) -> Result<Entry, SyncError> {
    let key = require_key(ctx)?;
    let cipher = cipher_path(file);
    let result = push_sealed(ctx, &key, name, file, &cipher);
    let _ = std::fs::remove_file(&cipher);
    result
}

fn push_sealed(
    ctx: &Context<'_>,
    key: &SyncKey,
    name: &str,
    file: &Path,
    cipher: &Path,
) -> Result<Entry, SyncError> {
    let size = key.seal_file(&header(name), file, cipher)?;
    if size > MAX_BYTES {
        return Err(SyncError::Invalid(format!(
            "Profile '{name}' is {} MB encrypted; the limit is {} MB. Leave plugins as references, \
             and history and other agents' skills out (save it again with \
             --exclude history,other-agents).",
            size.div_ceil(1024 * 1024),
            MAX_BYTES / (1024 * 1024)
        )));
    }
    let plain = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let object = object_name(key, name);
    for _ in 0..3 {
        let (row, mut values) = index(ctx, key)?;
        if !values.contains_key(&object) && values.len() >= MAX_PROFILES {
            return Err(SyncError::Invalid(format!(
                "At most {MAX_PROFILES} profiles are kept on the server; remove one with \
                 'haryx sync profile remove NAME' first"
            )));
        }
        ctx.objects.put_file(&object, cipher)?;
        let entry = Entry {
            name: name.to_owned(),
            bytes: plain,
            pushed_at: ctx.now,
        };
        values.insert(
            object.clone(),
            json!({"name": entry.name, "bytes": entry.bytes, "pushedAt": entry.pushed_at}),
        );
        if save_index(ctx, key, row.as_ref(), values)? {
            return Ok(entry);
        }
    }
    Err(SyncError::Busy)
}

/// Download profile `name`'s export file, decrypted, into `dest`. `false`: no such profile on the
/// server.
pub fn pull(ctx: &Context<'_>, name: &str, dest: &Path) -> Result<bool, SyncError> {
    let key = require_key(ctx)?;
    let object = object_name(&key, name);
    let cipher = cipher_path(dest);
    let result = ctx.objects.get_file(&object, &cipher).and_then(|found| {
        if !found {
            return Ok(false);
        }
        if key.open_file(&header(name), &cipher, dest)? {
            Ok(true)
        } else {
            Err(SyncError::Server(format!(
                "the server's copy of profile '{name}' does not open with this sync key; push it again"
            )))
        }
    });
    let _ = std::fs::remove_file(&cipher);
    result
}

/// Remove profile `name` from the server. `false`: there was none.
pub fn remove(ctx: &Context<'_>, name: &str) -> Result<bool, SyncError> {
    let key = require_key(ctx)?;
    let object = object_name(&key, name);
    for _ in 0..3 {
        let (row, mut values) = index(ctx, &key)?;
        if values.remove(&object).is_none() {
            return Ok(false);
        }
        ctx.objects.delete(&object)?;
        if save_index(ctx, &key, row.as_ref(), values)? {
            return Ok(true);
        }
    }
    Err(SyncError::Busy)
}

/// Delete every profile file this account has (`sync reset`). The server lists them, so this
/// works without the sync key too, and leaves no orphaned files to count against its limit.
pub fn delete_all_objects(ctx: &Context<'_>) -> Result<(), SyncError> {
    for name in ctx.objects.list()? {
        ctx.objects.delete(&name)?;
    }
    Ok(())
}
