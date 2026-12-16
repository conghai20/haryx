//! Files Notion hosts sit behind signed URLs that expire within the hour, so a note links its own
//! copy under `attachments/notion/` (stored in LFS by extension, like other attachments).

use std::path::Path;

use super::super::transport::Transport;
use crate::brain::config::{SkipReason, SkippedFile};
use crate::brain::stage::GIT_FILE_LIMIT;

pub const DIR: &str = "attachments/notion";

/// Hosts of Notion's signed file URLs.
const HOSTS: &[&str] = &[
    "prod-files-secure.s3.",
    "file.notion.so",
    "secure.notion-static.com",
];
/// A file bigger than this keeps its (expiring) link instead of a copy: the sync would leave a
/// larger copy out of git (most of Notion's file types are not stored in LFS).
const MAX_BYTES: u64 = GIT_FILE_LIMIT;

/// `markdown` with each Notion-hosted file link pointing at its copy in the vault (downloaded when
/// missing), and whether it held any. A file that could not be copied keeps its link and is added
/// to `skipped`.
pub fn localise<T: Transport>(
    t: &mut T,
    vault: &Path,
    markdown: &str,
    skipped: &mut Vec<SkippedFile>,
) -> (String, bool) {
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    let mut any = false;
    while let Some(start) = rest.find("https://") {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '>' | '<' | ']'))
            .unwrap_or(tail.len());
        let url = &tail[..end];
        match HOSTS
            .iter()
            .any(|h| url.contains(h))
            .then(|| copy(t, vault, url))
        {
            Some(Ok(local)) => {
                any = true;
                out.push_str(&local);
            }
            Some(Err(file)) => {
                any = true;
                out.push_str(url);
                if !skipped.iter().any(|s| s.path == file.path) {
                    skipped.push(file);
                }
            }
            None => out.push_str(url),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    (out, any)
}

/// The vault path of `url`'s copy, downloading it when it is not there yet; the file left out
/// when it could not be.
fn copy<T: Transport>(t: &mut T, vault: &Path, url: &str) -> Result<String, SkippedFile> {
    let rel = format!("{DIR}/{}", local_name(url).unwrap_or_default());
    let full = vault.join(&rel);
    let skip = |bytes: u64| SkippedFile {
        path: rel.clone(),
        bytes,
        reason: SkipReason::NotionLink,
    };
    if local_name(url).is_none() {
        return Err(skip(0));
    }
    if !full.exists() {
        let bytes = t.download(url).map_err(|_| skip(0))?;
        let size = bytes.len() as u64;
        if size > MAX_BYTES {
            return Err(skip(size));
        }
        let written = full
            .parent()
            .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            && std::fs::write(&full, bytes).is_ok();
        if !written {
            return Err(skip(size));
        }
    }
    Ok(rel.replace(' ', "%20"))
}

/// `<8 hex of the URL's path>-<file name>`: the path names the file, the query is the signature
/// that changes on every read.
pub fn local_name(url: &str) -> Option<String> {
    use sha2::Digest;
    let path = url.split(['?', '#']).next()?;
    let file = path.rsplit('/').next().filter(|f| !f.is_empty())?;
    let file = percent_decode(file);
    let safe: String = file
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '-'
            } else {
                c
            }
        })
        .collect();
    let hash: String = sha2::Sha256::digest(path.as_bytes())[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Some(format!("{hash}-{safe}"))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
