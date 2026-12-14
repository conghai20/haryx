//! Files Notion hosts sit behind signed URLs that expire within the hour, so a note links its own
//! copy under `attachments/notion/` (stored in LFS by extension, like other attachments).

use std::path::Path;

use super::super::transport::Transport;

pub const DIR: &str = "attachments/notion";

/// Hosts of Notion's signed file URLs.
const HOSTS: &[&str] = &[
    "prod-files-secure.s3.",
    "file.notion.so",
    "secure.notion-static.com",
];
/// A file bigger than this keeps its (expiring) link instead of a copy.
const MAX_BYTES: usize = 100 * 1024 * 1024;

/// `markdown` with each Notion-hosted file link pointing at its copy in the vault (downloaded when
/// missing), and whether it held any.
pub fn localise<T: Transport>(t: &mut T, vault: &Path, markdown: &str) -> (String, bool) {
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
            Some(Some(local)) => {
                any = true;
                out.push_str(&local);
            }
            Some(None) => {
                any = true;
                out.push_str(url);
            }
            None => out.push_str(url),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    (out, any)
}

/// The vault path of `url`'s copy, downloading it when it is not there yet.
fn copy<T: Transport>(t: &mut T, vault: &Path, url: &str) -> Option<String> {
    let name = local_name(url)?;
    let rel = format!("{DIR}/{name}");
    let full = vault.join(&rel);
    if !full.exists() {
        let bytes = t.download(url).ok().filter(|b| b.len() <= MAX_BYTES)?;
        std::fs::create_dir_all(full.parent()?).ok()?;
        std::fs::write(&full, bytes).ok()?;
    }
    Some(rel.replace(' ', "%20"))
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
