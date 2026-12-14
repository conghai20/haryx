//! excalidraw.com share links (`https://excalidraw.com/#json=<id>,<key>`): the scene sits encrypted
//! at json.excalidraw.com and the key never leaves the link. Format as in excalidraw/excalidraw
//! `packages/excalidraw/data/encode.ts` and `encryption.ts`:
//!
//! ```text
//! outer = BE32(1) | BE32(len M) | M | BE32(12) | IV | BE32(len C) | C
//! M     = {"version":2,"compression":"pako@1","encryption":"AES-GCM"}
//! C     = AES-128-GCM(key, IV, zlib(inner))
//! inner = BE32(1) | BE32(4) | "null" | BE32(len J) | J      (J: the scene JSON)
//! ```
//!
//! Older links hold `IV(12) | AES-GCM(JSON)`, or the whole buffer under an all-zero IV.

use std::io::{Read, Write};
use std::time::Duration;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;

use crate::oauth::http::{self, FetchError};

const GET_URL: &str = "https://json.excalidraw.com/api/v2/";
const POST_URL: &str = "https://json.excalidraw.com/api/v2/post/";
const LINK_PREFIX: &str = "https://excalidraw.com/#json=";
const IV_BYTES: usize = 12;
const KEY_BYTES: usize = 16;
const CONTAINER_VERSION: u32 = 1;
const TIMEOUT: Duration = Duration::from_secs(30);
/// json.excalidraw.com refuses bigger uploads.
const MAX_UPLOAD: usize = 4 * 1024 * 1024;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ShareError {
    #[error("that is not an excalidraw.com share link (https://excalidraw.com/#json=…)")]
    NotALink,
    #[error("the link's key does not open this drawing")]
    WrongKey,
    #[error("the drawing is not in a format HaryX reads: {0}")]
    Format(String),
    #[error("the drawing is too big to share as a link")]
    TooBig,
    #[error("excalidraw.com: {0}")]
    Fetch(String),
}

/// The id and the key in a share link.
pub fn parse_link(link: &str) -> Result<(String, [u8; KEY_BYTES]), ShareError> {
    let hash = link
        .trim()
        .split_once("#json=")
        .ok_or(ShareError::NotALink)?
        .1;
    let (id, key) = hash.split_once(',').ok_or(ShareError::NotALink)?;
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    if !ok(id) || !ok(key) {
        return Err(ShareError::NotALink);
    }
    let raw = URL_SAFE_NO_PAD
        .decode(key)
        .map_err(|_| ShareError::NotALink)?;
    let key: [u8; KEY_BYTES] = raw.try_into().map_err(|_| ShareError::NotALink)?;
    Ok((id.to_owned(), key))
}

pub fn link(id: &str, key: &[u8; KEY_BYTES]) -> String {
    format!("{LINK_PREFIX}{id},{}", URL_SAFE_NO_PAD.encode(key))
}

/// The scene a share link holds, as pretty JSON ready for a `.excalidraw` file.
pub fn import(link: &str) -> Result<String, ShareError> {
    let (id, key) = parse_link(link)?;
    let resp =
        http::get_no_redirect(&format!("{GET_URL}{id}"), &[], TIMEOUT).map_err(fetch_error)?;
    scene_file(&decode(&resp.body, &key)?)
}

/// Upload `scene` (a `.excalidraw` file's text) and return its new share link.
pub fn share(scene: &str) -> Result<String, ShareError> {
    let json: Value = serde_json::from_str(scene).map_err(|e| ShareError::Format(e.to_string()))?;
    check_scene(&json)?;
    let key: [u8; KEY_BYTES] = rand::random();
    let iv: [u8; IV_BYTES] = rand::random();
    let body = encode(&for_link(json).to_string(), &key, &iv)?;
    if body.len() > MAX_UPLOAD {
        return Err(ShareError::TooBig);
    }
    let resp = http::post_no_redirect(POST_URL, &[], &body, TIMEOUT).map_err(fetch_error)?;
    let reply: Value = resp.json().map_err(|e| ShareError::Fetch(e.to_string()))?;
    if reply["error_class"] == "RequestTooLargeError" {
        return Err(ShareError::TooBig);
    }
    let id = reply["id"]
        .as_str()
        .ok_or_else(|| ShareError::Fetch("no id in the reply".into()))?;
    Ok(link(id, &key))
}

fn fetch_error(e: FetchError) -> ShareError {
    match e {
        FetchError::Http { status: 404, .. } => {
            ShareError::Fetch("that drawing no longer exists".into())
        }
        FetchError::Http { status: 413, .. } => ShareError::TooBig,
        other => ShareError::Fetch(other.to_string()),
    }
}

/// The v2 container (or a legacy buffer) decrypted to the scene's JSON.
pub fn decode(buf: &[u8], key: &[u8; KEY_BYTES]) -> Result<Value, ShareError> {
    let cipher = Aes128Gcm::new(key.into());
    if let Some(chunks) = split(buf)
        && let [meta, iv, data] = chunks.as_slice()
        && iv.len() == IV_BYTES
    {
        let meta: Value =
            serde_json::from_slice(meta).map_err(|e| ShareError::Format(e.to_string()))?;
        let plain = cipher
            .decrypt(Nonce::from_slice(iv), *data)
            .map_err(|_| ShareError::WrongKey)?;
        let inner = if meta["compression"].is_string() {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(plain.as_slice())
                .read_to_end(&mut out)
                .map_err(|e| ShareError::Format(e.to_string()))?;
            out
        } else {
            plain
        };
        let parts =
            split(&inner).ok_or_else(|| ShareError::Format("bad inner container".into()))?;
        let contents = parts
            .last()
            .ok_or_else(|| ShareError::Format("empty".into()))?;
        return serde_json::from_slice(contents).map_err(|e| ShareError::Format(e.to_string()));
    }
    // Legacy: IV then ciphertext, else the whole buffer under a zero IV.
    let legacy = buf
        .get(IV_BYTES..)
        .and_then(|data| {
            cipher
                .decrypt(Nonce::from_slice(&buf[..IV_BYTES]), data)
                .ok()
        })
        .or_else(|| {
            cipher
                .decrypt(Nonce::from_slice(&[0u8; IV_BYTES]), buf)
                .ok()
        })
        .ok_or(ShareError::WrongKey)?;
    serde_json::from_slice(&legacy).map_err(|e| ShareError::Format(e.to_string()))
}

/// The v2 container for `scene_json`, as excalidraw.com writes it.
pub fn encode(
    scene_json: &str,
    key: &[u8; KEY_BYTES],
    iv: &[u8; IV_BYTES],
) -> Result<Vec<u8>, ShareError> {
    let inner = concat(&[b"null", scene_json.as_bytes()]);
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&inner)
        .map_err(|e| ShareError::Format(e.to_string()))?;
    let zipped = z.finish().map_err(|e| ShareError::Format(e.to_string()))?;
    let sealed = Aes128Gcm::new(key.into())
        .encrypt(Nonce::from_slice(iv), zipped.as_slice())
        .map_err(|_| ShareError::Format("encryption failed".into()))?;
    let meta = br#"{"version":2,"compression":"pako@1","encryption":"AES-GCM"}"#;
    Ok(concat(&[meta, iv, &sealed]))
}

fn concat(buffers: &[&[u8]]) -> Vec<u8> {
    let mut out = CONTAINER_VERSION.to_be_bytes().to_vec();
    for b in buffers {
        out.extend_from_slice(&(b.len() as u32).to_be_bytes());
        out.extend_from_slice(b);
    }
    out
}

fn split(buf: &[u8]) -> Option<Vec<&[u8]>> {
    let version = u32::from_be_bytes(buf.get(..4)?.try_into().ok()?);
    if version == 0 || version > CONTAINER_VERSION {
        return None;
    }
    let mut chunks = Vec::new();
    let mut at = 4;
    while at < buf.len() {
        let len = u32::from_be_bytes(buf.get(at..at + 4)?.try_into().ok()?) as usize;
        at += 4;
        chunks.push(buf.get(at..at + len)?);
        at += len;
    }
    Some(chunks)
}

fn check_scene(json: &Value) -> Result<(), ShareError> {
    if json["type"] != "excalidraw" || !json["elements"].is_array() {
        return Err(ShareError::Format(
            "not an Excalidraw scene (type \"excalidraw\" with elements)".into(),
        ));
    }
    Ok(())
}

/// What the site sends: no `files` (images travel separately and are not shared here).
fn for_link(mut json: Value) -> Value {
    if let Some(o) = json.as_object_mut() {
        o.remove("files");
    }
    json
}

/// A `.excalidraw` file's text for an imported scene.
fn scene_file(json: &Value) -> Result<String, ShareError> {
    check_scene(json)?;
    let mut scene = json.clone();
    scene["source"] = Value::from("https://excalidraw.com");
    if scene.get("files").is_none() {
        scene["files"] = Value::Object(Default::default());
    }
    let mut text =
        serde_json::to_string_pretty(&scene).map_err(|e| ShareError::Format(e.to_string()))?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = r##"{"type":"excalidraw","version":2,"source":"https://excalidraw.com","elements":[{"id":"r1","type":"rectangle","x":0,"y":0,"width":10,"height":10}],"appState":{"viewBackgroundColor":"#ffffff"}}"##;

    #[test]
    fn a_scene_round_trips_through_the_v2_container() {
        let key = [7u8; KEY_BYTES];
        let buf = encode(SCENE, &key, &[3u8; IV_BYTES]).unwrap();
        assert_eq!(&buf[..4], &[0, 0, 0, 1]);
        let back = decode(&buf, &key).unwrap();
        assert_eq!(back, serde_json::from_str::<Value>(SCENE).unwrap());
        assert_eq!(decode(&buf, &[8u8; KEY_BYTES]), Err(ShareError::WrongKey));
    }

    #[test]
    fn legacy_buffers_still_open() {
        let key = [9u8; KEY_BYTES];
        let cipher = Aes128Gcm::new((&key).into());
        let iv = [5u8; IV_BYTES];
        let mut with_iv = iv.to_vec();
        with_iv.extend(
            cipher
                .encrypt(Nonce::from_slice(&iv), SCENE.as_bytes())
                .unwrap(),
        );
        assert_eq!(decode(&with_iv, &key).unwrap()["elements"][0]["id"], "r1");
        let zero_iv = cipher
            .encrypt(Nonce::from_slice(&[0u8; IV_BYTES]), SCENE.as_bytes())
            .unwrap();
        assert_eq!(decode(&zero_iv, &key).unwrap()["elements"][0]["id"], "r1");
    }

    #[test]
    fn links_parse_and_print() {
        let key = [1u8; KEY_BYTES];
        let l = link("abc_DEF-1", &key);
        assert_eq!(parse_link(&l).unwrap(), ("abc_DEF-1".to_owned(), key));
        assert_eq!(
            parse_link("https://excalidraw.com/#room=a,b"),
            Err(ShareError::NotALink)
        );
        assert_eq!(
            parse_link("https://excalidraw.com/#json=a,short"),
            Err(ShareError::NotALink)
        );
        assert_eq!(
            parse_link("https://excalidraw.com/#json=a/b,AQEBAQEBAQEBAQEBAQEBAQ"),
            Err(ShareError::NotALink)
        );
    }

    #[test]
    fn only_scenes_are_shared_and_imported_files_are_complete() {
        assert!(matches!(
            share(r#"{"type":"other"}"#),
            Err(ShareError::Format(_))
        ));
        let text = scene_file(&serde_json::from_str(SCENE).unwrap()).unwrap();
        let back: Value = serde_json::from_str(&text).unwrap();
        assert!(back["files"].is_object());
        assert!(
            for_link(serde_json::json!({"files": {}, "type": "excalidraw"}))
                .get("files")
                .is_none()
        );
    }
}
