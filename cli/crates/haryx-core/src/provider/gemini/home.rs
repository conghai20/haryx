//! Each account's own Gemini CLI home, and `run`.
//!
//! `run` points `GEMINI_CLI_HOME` at `homes/<num>/`, whose `.gemini/` links the user's shared
//! items (extensions, commands, skills, agents, `GEMINI.md`, trusted folders) to the default
//! `.gemini`, and holds a copy of the user's `settings.json` with the account's auth type. The key
//! goes in through the environment only: Gemini CLI's own keychain item is global, not per home.
//! Sessions then land in the account's own `tmp/`, so usage needs no attribution.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::{Account, GeminiStore, files};
use crate::fsutil::{self, WriteOptions};
use crate::{Error, Result};

/// Items of the default `.gemini` that every account shares.
const SHARED: &[&str] = &[
    "extensions",
    "commands",
    "skills",
    "agents",
    "GEMINI.md",
    "trustedFolders.json",
];

/// Variables that choose Gemini CLI's auth or home. `run` clears them all before setting the
/// account's, so a stray shell export cannot sign the session in as someone else.
pub const AUTH_VARS: &[&str] = &[
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_CLOUD_PROJECT",
    "GOOGLE_CLOUD_PROJECT_ID",
    "GOOGLE_CLOUD_LOCATION",
    "GOOGLE_GENAI_USE_VERTEXAI",
    "GOOGLE_GENAI_USE_GCA",
    "GOOGLE_GEMINI_BASE_URL",
    "GEMINI_CLI_USE_COMPUTE_ADC",
    "GEMINI_CLI_HOME",
];

/// `homes/<num>`: the value of `GEMINI_CLI_HOME` for an account.
pub fn account_home(store_root: &Path, num: i64) -> PathBuf {
    store_root.join("homes").join(num.to_string())
}

/// Ready an account's home and return it, with any warnings for the user.
pub fn prepare(store: &GeminiStore, account: &Account) -> Result<(PathBuf, Vec<String>)> {
    let home = account_home(store.root(), account.num);
    let dot = home.join(".gemini");
    std::fs::create_dir_all(&dot)?;
    let shared = store.default_gemini_dir();
    let mut warnings = Vec::new();
    for name in SHARED {
        if let Err(e) = link_shared(&shared.join(name), &dot.join(name)) {
            log::debug!("could not share {name} with account home: {e}");
        }
    }
    let user_settings = std::fs::read_to_string(shared.join("settings.json")).unwrap_or_default();
    let auth = account.credential.auth_type();
    let settings = files::with_auth_type(&user_settings, auth).unwrap_or_else(|_| {
        warnings.push(format!(
            "{} is not plain JSON, so this session runs without your Gemini settings",
            shared.join("settings.json").display()
        ));
        files::with_auth_type("", auth).expect("empty settings always parse")
    });
    fsutil::atomic_write_text(
        &dot.join("settings.json"),
        &settings,
        WriteOptions::default(),
    )?;
    Ok((home, warnings))
}

/// Link `target` at `link` when the target exists and nothing of the user's is at `link`.
fn link_shared(target: &Path, link: &Path) -> std::io::Result<()> {
    if !target.exists() {
        return Ok(());
    }
    if fsutil::is_link(link) {
        if fsutil::link_points_at(link, target) {
            return Ok(());
        }
        fsutil::remove_link(link)?;
    } else if link.exists() {
        return Ok(());
    }
    fsutil::make_link(target, link)
}

/// What a `run` sets in the environment, after clearing every [`AUTH_VARS`] entry.
pub fn run_env(
    store: &GeminiStore,
    account: &Account,
    home: &Path,
) -> Result<Vec<(String, OsString)>> {
    let mut set: Vec<(String, OsString)> = store
        .env_vars(account)?
        .into_iter()
        .map(|(k, v)| (k, OsString::from(v)))
        .collect();
    set.push(("GEMINI_CLI_HOME".into(), home.as_os_str().to_owned()));
    Ok(set)
}

/// Replace this process with `gemini` signed in as `account`, in its own home (see [`prepare`]).
pub fn exec_gemini(
    store: &GeminiStore,
    account: &Account,
    home: &Path,
    args: &[String],
) -> Result<()> {
    let bin = gemini_bin()?;
    let set = run_env(store, account, home)?;
    let set: Vec<(&str, OsString)> = set.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    crate::session_manager::exec(&bin, args, &set, AUTH_VARS)
}

/// The `gemini` on PATH.
pub fn gemini_bin() -> Result<PathBuf> {
    crate::spawn::resolve(
        std::ffi::OsStr::new("gemini"),
        std::env::var_os("PATH").as_deref(),
    )
    .ok_or_else(|| {
        Error::Session(format!(
            "Gemini CLI is not installed (no `gemini` on PATH). Install it: {}",
            super::INSTALL_HINT
        ))
    })
}

/// `gemini --version`, when it answers with a version; remembered per executable ([`crate::tool_version`]).
pub fn gemini_version(bin: &Path) -> Option<String> {
    crate::tool_version::cached(bin, |bin| {
        let opts = crate::spawn::RunOptions {
            env: vec![("NO_COLOR".into(), "1".into())],
            timeout: Some(VERSION_TIMEOUT),
            ..Default::default()
        };
        let out = crate::spawn::run(&[bin.as_os_str(), "--version".as_ref()], &opts).ok()?;
        parse_version(&out.stdout)
    })
}

/// `gemini --version` starts Node, which can take a few seconds on a cold disk.
const VERSION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// The first word that starts with a digit (`0.73.0`, from `0.73.0` or `gemini v0.73.0`).
pub fn parse_version(stdout: &str) -> Option<String> {
    stdout
        .split_whitespace()
        .map(|w| w.trim_start_matches('v'))
        .find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(str::to_owned)
}

/// Whether `version` (`0.73.0-nightly`, `0.25.0`) is at least [`super::MIN_VERSION`].
pub fn is_supported(version: &str) -> bool {
    at_least(version, super::MIN_VERSION)
}

/// Whether dotted `version` is at least `min`, numerically (`1.10.0` > `1.9.9`).
pub fn at_least(version: &str, min: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parts(version) >= parts(min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_supported("0.25.0"));
        assert!(is_supported("0.73.0-nightly.20261202"));
        assert!(is_supported("1.0.0"));
        assert!(!is_supported("0.24.9"));
        assert!(!is_supported("0.9.0"));
    }

    #[test]
    fn reads_the_version_word() {
        assert_eq!(parse_version("0.73.0\n").as_deref(), Some("0.73.0"));
        assert_eq!(parse_version("gemini v0.25.1").as_deref(), Some("0.25.1"));
        assert_eq!(parse_version("error"), None);
    }
}
