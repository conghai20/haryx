//! Linux: Secret Service items found by attributes, through `secret-tool` (libsecret).
//! `Ok(None)` from each function means "not this OS".

use super::{Item, KeychainEntry};
#[cfg(not(all(unix, not(target_os = "macos"))))]
use crate::error::Result;

/// `secret-tool search --all` output for one item: the value of `attribute.<account>` and of
/// `secret`. The secret line is read from a pipe, never logged.
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
fn parse_search(listing: &str, account_attribute: &str) -> Option<KeychainEntry> {
    let account_key = format!("attribute.{account_attribute}");
    let mut account = None;
    let mut password = None;
    for line in listing.lines() {
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        match key.trim() {
            "secret" if password.is_none() => password = Some(value.to_owned()),
            k if k == account_key && account.is_none() => account = Some(value.trim().to_owned()),
            _ => {}
        }
    }
    Some(KeychainEntry {
        account: account.unwrap_or_default(),
        password: password?,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::time::Duration;

    use super::{Item, KeychainEntry, parse_search};
    use crate::error::{Error, Result};
    use crate::spawn::{self, RunOptions, RunOutput};

    const TIMEOUT: Duration = Duration::from_secs(10);

    fn parts(item: &Item) -> (&str, &[(String, String)], &str) {
        match item {
            Item::SecretService {
                label,
                attributes,
                account_attribute,
            } => (
                label.as_str(),
                attributes.as_slice(),
                account_attribute.as_str(),
            ),
            _ => unreachable!("only Secret Service items reach linux.rs"),
        }
    }

    fn run(args: Vec<&str>, input: Option<&str>) -> Result<RunOutput> {
        let argv: Vec<&str> = std::iter::once("secret-tool").chain(args).collect();
        let opts = RunOptions {
            input: input.map(|s| s.as_bytes().to_vec()),
            timeout: Some(TIMEOUT),
            ..Default::default()
        };
        spawn::run(&argv, &opts)
            .map_err(|e| Error::Credential(format!("secret-tool did not run: {e}")))
    }

    fn attrs(attributes: &[(String, String)]) -> Vec<&str> {
        attributes
            .iter()
            .flat_map(|(k, v)| [k.as_str(), v.as_str()])
            .collect()
    }

    pub fn find(item: &Item) -> Result<Option<Option<KeychainEntry>>> {
        let (_, attributes, account_attribute) = parts(item);
        let mut args = vec!["search", "--unlock"];
        args.extend(attrs(attributes));
        let out = run(args, None)?;
        if !out.success() && !out.stderr.trim().is_empty() {
            return Err(Error::Credential(format!(
                "secret-tool search: {}",
                out.stderr.trim()
            )));
        }
        // secret-tool prints the secret on stdout and the attributes on stderr.
        let listing = format!("{}\n{}", out.stdout, out.stderr);
        Ok(Some(parse_search(&listing, account_attribute)))
    }

    pub fn store(item: &Item, entry: &KeychainEntry) -> Result<Option<()>> {
        delete(item)?;
        let (label, attributes, account_attribute) = parts(item);
        let mut args = vec!["store", "--label", label];
        args.extend(attrs(attributes));
        args.extend([account_attribute, entry.account.as_str()]);
        let out = run(args, Some(&entry.password))?;
        if out.success() {
            Ok(Some(()))
        } else {
            Err(Error::Credential(format!(
                "secret-tool store: {}",
                out.stderr.trim()
            )))
        }
    }

    pub fn delete(item: &Item) -> Result<Option<()>> {
        let (_, attributes, _) = parts(item);
        let mut args = vec!["clear"];
        args.extend(attrs(attributes));
        let out = run(args, None)?;
        if out.success() || out.stderr.trim().is_empty() {
            Ok(Some(()))
        } else {
            Err(Error::Credential(format!(
                "secret-tool clear: {}",
                out.stderr.trim()
            )))
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(super) use imp::{delete, find, store};

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(super) fn find(_item: &Item) -> Result<Option<Option<KeychainEntry>>> {
    Ok(None)
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(super) fn store(_item: &Item, _entry: &KeychainEntry) -> Result<Option<()>> {
    Ok(None)
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(super) fn delete(_item: &Item) -> Result<Option<()>> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::parse_search;

    #[test]
    fn reads_the_account_attribute_and_the_secret() {
        let listing = "[/org/freedesktop/secrets/collection/login/7]\nlabel = zed-github-account\n\
                       secret = tok\ncreated = 2026-12-01\nattribute.url = https://zed.dev\n\
                       attribute.username = 4242\n";
        let e = parse_search(listing, "username").unwrap();
        assert_eq!((e.account.as_str(), e.password.as_str()), ("4242", "tok"));
        assert!(parse_search("", "username").is_none());
    }
}
