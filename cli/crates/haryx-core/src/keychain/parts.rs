//! A HaryX-owned value too long for one `security -i` line, stored as several items.
//!
//! The item itself holds a manifest, `haryx-parts/1 <count> <sha256>`, and the value is split on character
//! boundaries into `<account>#part1`, `<account>#part2`, …, each short enough for one stdin line. Every
//! item is created and read by `/usr/bin/security`, so its partition list stays `apple-tool:` and reads
//! never prompt. A value written in process instead (Security.framework) gets the writing binary's
//! partition, which an ad-hoc signed haryx changes on every build, and every later `security` read prompts.
//!
//! Only services HaryX alone reads are split ([`is_owned`]). Claude Code, Codex and claude-swap expect one
//! item, so theirs go to `security` in argv, as Claude Code writes its own.
//!
//! Parts are written before the manifest and the digest is checked on read, so a read racing a write fails
//! (a transient Keychain error) rather than returning a mix of two values.

use sha2::{Digest, Sha256};

use super::{KeychainError, SECURITY_STDIN_LINE_LIMIT, Security};

const MANIFEST_PREFIX: &str = "haryx-parts/1 ";
/// The widest part number each part's line budgets for; 9,999 parts (tens of MB) are never written.
const MAX_PART_NUMBER: usize = 9999;

/// Whether only HaryX reads items of this service: its slot backups (`haryx`) and `haryx-*` secrets.
pub(super) fn is_owned(service: &str) -> bool {
    service == "haryx" || service.starts_with("haryx-")
}

fn part_account(account: &str, number: usize) -> String {
    format!("{account}#part{number}")
}

fn digest(value: &str) -> String {
    super::hex(&Sha256::digest(value.as_bytes()))
}

fn manifest(count: usize, value: &str) -> String {
    format!("{MANIFEST_PREFIX}{count} {}", digest(value))
}

/// `(count, digest)` when `value` is a manifest.
fn parse_manifest(value: &str) -> Option<(usize, &str)> {
    let (count, digest) = value.strip_prefix(MANIFEST_PREFIX)?.split_once(' ')?;
    Some((count.parse().ok().filter(|&n| n > 0)?, digest))
}

/// `value` cut into pieces of at most `max_bytes`, never inside a character.
fn split(value: &str, max_bytes: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = value;
    while !rest.is_empty() {
        let mut end = max_bytes.min(rest.len());
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, tail) = rest.split_at(end);
        parts.push(part);
        rest = tail;
    }
    parts
}

impl Security {
    /// Write `password` as parts plus a manifest, then drop parts a longer earlier value left behind.
    pub(super) fn add_in_parts(
        &self,
        service: &str,
        account: &str,
        password: &str,
    ) -> Result<(), KeychainError> {
        let overhead =
            Self::add_command(service, &part_account(account, MAX_PART_NUMBER), "").len();
        // Each byte is two hex digits; a 4-byte character needs room for at least one.
        let max_bytes = SECURITY_STDIN_LINE_LIMIT.saturating_sub(overhead) / 2;
        if max_bytes < 4 {
            return Err(KeychainError::Failed(format!(
                "Keychain item name too long to store a value in parts: {service} / {account}"
            )));
        }
        let parts = split(password, max_bytes);
        for (index, part) in parts.iter().enumerate() {
            let name = part_account(account, index + 1);
            self.add_via_stdin(Self::add_command(service, &name, part))?;
        }
        let manifest = manifest(parts.len(), password);
        self.add_via_stdin(Self::add_command(service, account, &manifest))?;
        self.delete_parts_from(service, account, parts.len() + 1)
    }

    /// The whole value when `value` is a manifest, else `value` unchanged.
    pub(super) fn assemble(
        &self,
        service: &str,
        account: &str,
        value: String,
        timeout: Option<std::time::Duration>,
    ) -> Result<String, KeychainError> {
        let Some((count, expected)) = parse_manifest(&value) else {
            return Ok(value);
        };
        let mut whole = String::new();
        for number in 1..=count {
            let name = part_account(account, number);
            match self.get_item(service, &name, timeout)? {
                Some(part) => whole.push_str(&part),
                None => {
                    return Err(KeychainError::Failed(format!(
                        "Keychain item {service} / {account} is missing part {number} of {count}"
                    )));
                }
            }
        }
        if digest(&whole) != expected {
            return Err(KeychainError::Failed(format!(
                "Keychain item {service} / {account} changed while it was read; try again"
            )));
        }
        Ok(whole)
    }

    /// Delete `#part<first>`, `#part<first + 1>`, … up to the first one that is absent.
    pub(super) fn delete_parts_from(
        &self,
        service: &str,
        account: &str,
        first: usize,
    ) -> Result<(), KeychainError> {
        let mut number = first;
        while self.delete_item(service, &part_account(account, number))? {
            number += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_haryx_services_are_owned() {
        assert!(is_owned("haryx") && is_owned("haryx-account") && is_owned("haryx-codex"));
        for foreign in [
            "Claude Code-credentials",
            "Claude Code",
            "Codex Auth",
            "codex",
            "claude-swap",
            "haryxx",
        ] {
            assert!(!is_owned(foreign), "{foreign}");
        }
    }

    #[test]
    fn split_never_cuts_a_character_and_rejoins_exactly() {
        let value = "aé€😀".repeat(50);
        for max in 4..12 {
            let parts = split(&value, max);
            assert!(parts.iter().all(|p| !p.is_empty() && p.len() <= max));
            assert_eq!(parts.concat(), value);
        }
        assert!(split("", 8).is_empty());
    }

    #[test]
    fn manifest_round_trips_and_ordinary_values_are_not_manifests() {
        let m = manifest(3, "secret");
        assert_eq!(parse_manifest(&m), Some((3, digest("secret").as_str())));
        for plain in [
            "{\"a\":1}",
            "haryx-parts/1 ",
            "haryx-parts/1 0 abc",
            "haryx-parts/1 x abc",
        ] {
            assert_eq!(parse_manifest(plain), None, "{plain}");
        }
    }
}
