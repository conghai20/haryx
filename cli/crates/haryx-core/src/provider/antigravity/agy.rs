//! Running the unmodified `agy` in an account's profile: sign-in and sessions ([`exec`]), quota
//! ([`quota`], `agy usage --json`), the version, and the installer.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::{Account, AntigravityStore};
use crate::{Error, Result};

/// Puts a profile's sign-in in a file inside it rather than the one global keyring item.
const FILE_TOKENS: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";
/// `agy usage` asks Google's servers; a slow network must not hang a list.
const QUOTA_TIMEOUT: Duration = Duration::from_secs(30);
const VERSION_TIMEOUT: Duration = Duration::from_secs(20);

/// Google's installer, per platform (antigravity.google/docs/getting-started).
pub const INSTALL_SCRIPT: &str = if cfg!(windows) {
    "irm https://antigravity.google/cli/install.ps1 | iex"
} else {
    "curl -fsSL https://antigravity.google/cli/install.sh | bash"
};
/// Homebrew's cask, preferred on a Mac that has Homebrew (it then owns updates).
const BREW_ARGS: &[&str] = &["install", "--cask", "antigravity-cli"];

/// One quota bucket of `agy usage --json`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quota {
    /// "Gemini Models", "Claude and GPT models".
    pub group: String,
    /// "weekly" or "5h".
    pub window: String,
    pub remaining_fraction: f64,
    /// RFC 3339; none for a bucket that was never used.
    pub reset_time: Option<String>,
}

/// The `agy` on PATH, else where Google's installers put it.
pub fn bin() -> Result<PathBuf> {
    let home = crate::paths::home_dir()?;
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    find(std::env::var_os("PATH").as_deref(), &home, local.as_deref()).ok_or_else(|| {
        Error::Session(format!(
            "Antigravity CLI is not installed (no `agy` found). Install it: {} --provider \
             antigravity install",
            crate::AI_PROG
        ))
    })
}

fn find(path_var: Option<&OsStr>, home: &Path, local_app_data: Option<&Path>) -> Option<PathBuf> {
    let name = OsStr::new("agy");
    let mut dirs = vec![home.join(".local").join("bin")];
    if cfg!(windows) {
        dirs.extend(local_app_data.map(|d| d.join("agy").join("bin")));
    } else {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    crate::spawn::resolve(name, path_var)
        .filter(|p| p.is_file())
        .or_else(|| {
            dirs.iter().find_map(|d| {
                crate::spawn::resolve(name, Some(d.as_os_str())).filter(|p| p.is_file())
            })
        })
}

/// `agy --version`, remembered per executable ([`crate::tool_version`]).
pub fn version(bin: &Path) -> Option<String> {
    crate::tool_version::cached(bin, |bin| {
        let opts = crate::spawn::RunOptions {
            timeout: Some(VERSION_TIMEOUT),
            ..Default::default()
        };
        let out = crate::spawn::run(&[bin.as_os_str(), "--version".as_ref()], &opts).ok()?;
        crate::provider::gemini::home::parse_version(&out.stdout)
    })
}

pub fn is_supported(version: &str) -> bool {
    crate::provider::gemini::home::at_least(version, super::MIN_VERSION)
}

/// Variables that make agy sign in some other way than the profile's Google sign-in (an API key,
/// Application Default Credentials) or talk to another server. Taken out of the quota and sign-in
/// runs, whose answers must be the profile's account; a `run` keeps them, as the user set them.
/// Each is read by agy 1.5.24 (its own messages name them).
const SIGN_IN_VARS: &[&str] = &[
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "AGY_ADC_AUTH",
    "GOOGLE_GEMINI_BASE_URL",
    "CLOUD_CODE_URL",
];

/// Set for quota runs: a background check must not update agy (the Homebrew cask sets the same).
const QUOTA_SET: &[(&str, &str)] = &[("NO_COLOR", "1"), ("AGY_CLI_DISABLE_AUTO_UPDATE", "true")];

/// The arguments and variable that run agy in `account`'s profile.
fn profile_args(account: &Account) -> (String, (&'static str, OsString)) {
    (
        format!("--app_data_dir={}", account.profile),
        (FILE_TOKENS, OsString::from("1")),
    )
}

/// How a quota run starts: in the profile, without [`SIGN_IN_VARS`], with [`QUOTA_SET`].
fn quota_options(account: &Account) -> crate::spawn::RunOptions {
    let (_, (name, value)) = profile_args(account);
    let set = QUOTA_SET
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)));
    crate::spawn::RunOptions {
        env: std::iter::once((name.into(), value)).chain(set).collect(),
        env_remove: SIGN_IN_VARS.iter().map(OsString::from).collect(),
        timeout: Some(QUOTA_TIMEOUT),
        ..Default::default()
    }
}

/// How often a sign-in run looks for the saved sign-in, and how long agy then has to finish writing
/// its profile before it is ended.
const SIGN_IN_POLL: Duration = Duration::from_millis(300);
const SIGN_IN_SETTLE: Duration = Duration::from_millis(1500);

/// Sign an account in with agy, and end agy as soon as the sign-in is saved instead of leaving its
/// chat open: the apps' sign-in window. A profile already signed in starts signed out (its sign-in
/// is set aside, and put back if this run ends without a new one).
pub fn sign_in(store: &AntigravityStore, account: &Account) -> Result<()> {
    store.restore_sign_in(account)?;
    let token = store.token_path(account);
    if token.is_file() {
        std::fs::rename(&token, store.previous_token_path(account))?;
    }
    let (flag, (name, value)) = profile_args(account);
    let mut command = std::process::Command::new(bin()?);
    command.arg(flag).env(name, value);
    for var in SIGN_IN_VARS {
        command.env_remove(var);
    }
    let mut child = command
        .spawn()
        .map_err(|e| Error::Session(format!("Could not start Antigravity CLI: {e}")))?;
    let signed_in = loop {
        if token.is_file() {
            std::thread::sleep(SIGN_IN_SETTLE);
            break true;
        }
        if child.try_wait()?.is_some() {
            break token.is_file();
        }
        std::thread::sleep(SIGN_IN_POLL);
    };
    let _ = child.kill();
    let _ = child.wait();
    store.restore_sign_in(account)?;
    if signed_in {
        Ok(())
    } else {
        Err(Error::Session(
            "Antigravity CLI closed before the Google sign-in finished.".into(),
        ))
    }
}

/// Replace this process with agy in the account's profile, in the current folder. The first run
/// in a new profile is agy's own Google sign-in.
pub fn exec(account: &Account, args: &[String]) -> Result<()> {
    let (flag, var) = profile_args(account);
    let argv: Vec<String> = std::iter::once(flag).chain(args.iter().cloned()).collect();
    crate::session_manager::exec(&bin()?, &argv, &[var], &[])
}

/// The account's quota, from `agy usage --json` in its profile.
pub fn quota(store: &AntigravityStore, account: &Account) -> Result<Vec<Quota>> {
    if !store.signed_in(account) {
        return Err(Error::Session("not signed in".into()));
    }
    let (flag, _) = profile_args(account);
    let bin = bin()?;
    let opts = quota_options(account);
    let argv: [&OsStr; 4] = [
        bin.as_os_str(),
        flag.as_ref(),
        "usage".as_ref(),
        "--json".as_ref(),
    ];
    let out = crate::spawn::run(&argv, &opts)
        .map_err(|e| Error::Session(format!("agy usage did not answer: {e}")))?;
    parse_quota(&out.stdout).ok_or_else(|| {
        let said = [out.stdout.trim(), out.stderr.trim()]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("no output");
        Error::Session(format!(
            "agy usage: {}",
            said.lines().next().unwrap_or(said)
        ))
    })
}

fn parse_quota(stdout: &str) -> Option<Vec<Quota>> {
    let v: Value = serde_json::from_str(stdout.trim()).ok()?;
    let groups = v.pointer("/command/data/groups")?.as_array()?;
    Some(
        groups
            .iter()
            .flat_map(|g| {
                let group = g["name"].as_str().unwrap_or_default().to_owned();
                g["buckets"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    // A disabled bucket does not limit the account, and a fraction outside 0..=1 is
                    // not one agy means: either would make the account look spent.
                    .filter(|b| b["disabled"].as_bool() != Some(true))
                    .filter_map(move |b| {
                        Some(Quota {
                            group: group.clone(),
                            window: b["window"].as_str()?.to_owned(),
                            remaining_fraction: b["remaining_fraction"]
                                .as_f64()
                                .filter(|f| (0.0..=1.0).contains(f))?,
                            reset_time: b["reset_time"]
                                .as_str()
                                .filter(|t| !t.starts_with("1970-"))
                                .map(str::to_owned),
                        })
                    })
            })
            .collect(),
    )
}

/// The email of the last sign-in in a profile's logs (`applyAuthResult: email=…,`), newest log
/// last. Logs only: the token file is never opened.
pub fn email_in_logs(profile: &Path) -> Option<String> {
    let mut logs: Vec<PathBuf> = std::fs::read_dir(profile.join("log"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .collect();
    logs.sort();
    logs.push(profile.join("cli.log"));
    // Newest first, stopping at the first log that has a sign-in.
    logs.iter()
        .rev()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .find_map(|text| last_email(&text))
}

fn last_email(log: &str) -> Option<String> {
    const MARK: &str = "applyAuthResult: email=";
    log.lines()
        .rev()
        .filter_map(|l| l.split_once(MARK).map(|(_, rest)| rest))
        .map(|rest| rest.split([',', ' ']).next().unwrap_or_default())
        .find(|e| e.contains('@'))
        .map(str::to_owned)
}

/// How `install` gets agy here, as a person would type it.
pub fn install_line(path_var: Option<&OsStr>, macos: bool) -> String {
    match brew(path_var, macos) {
        Some(_) => format!("brew {}", BREW_ARGS.join(" ")),
        None => INSTALL_SCRIPT.to_owned(),
    }
}

fn brew(path_var: Option<&OsStr>, macos: bool) -> Option<PathBuf> {
    macos
        .then(|| crate::spawn::resolve(OsStr::new("brew"), path_var))
        .flatten()
}

/// Install agy in this terminal: Homebrew's cask on a Mac with Homebrew, else Google's script.
pub fn install() -> Result<()> {
    let path = std::env::var_os("PATH");
    let mut command = match brew(path.as_deref(), cfg!(target_os = "macos")) {
        Some(brew) => {
            let mut c = std::process::Command::new(brew);
            c.args(BREW_ARGS);
            c
        }
        None if cfg!(windows) => {
            let mut c = std::process::Command::new("powershell.exe");
            c.args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                INSTALL_SCRIPT,
            ]);
            c
        }
        None => {
            let mut c = std::process::Command::new("/bin/sh");
            c.args(["-c", INSTALL_SCRIPT]);
            c
        }
    };
    let status = command
        .status()
        .map_err(|e| Error::General(format!("Could not start the Antigravity installer: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::General(format!(
            "The Antigravity installer failed ({status}); its output above says why."
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USAGE: &str = r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
        {"name":"Gemini Models","buckets":[
          {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.91,"reset_time":"2026-12-08T06:15:37Z"},
          {"id":"gemini-5h","window":"5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}]},
        {"name":"Claude and GPT models","buckets":[]}]}}}"#;

    #[test]
    fn reads_quota_buckets_and_drops_unused_reset_times() {
        let q = parse_quota(USAGE).unwrap();
        assert_eq!(q.len(), 2);
        assert_eq!(q[0].group, "Gemini Models");
        assert_eq!(q[0].window, "weekly");
        assert!((q[0].remaining_fraction - 0.91).abs() < 1e-9);
        assert_eq!(q[0].reset_time.as_deref(), Some("2026-12-08T06:15:37Z"));
        assert_eq!(q[1].reset_time, None);
        assert_eq!(parse_quota("Error: Please sign in"), None);
    }

    #[test]
    fn skips_disabled_buckets_and_fractions_outside_0_to_1() {
        let usage = r#"{"command":{"data":{"groups":[{"name":"G","buckets":[
          {"window":"weekly","remaining_fraction":0.4},
          {"window":"5h","remaining_fraction":0,"disabled":true},
          {"window":"daily","remaining_fraction":1.5},
          {"window":"hourly","remaining_fraction":-0.2},
          {"window":"monthly","remaining_fraction":1,"disabled":false}]}]}}}"#;
        let q = parse_quota(usage).unwrap();
        let windows: Vec<&str> = q.iter().map(|b| b.window.as_str()).collect();
        assert_eq!(windows, ["weekly", "monthly"]);
    }

    #[test]
    fn quota_and_sign_in_runs_drop_variables_that_change_agys_sign_in() {
        for name in [
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "AGY_ADC_AUTH",
            "GOOGLE_GEMINI_BASE_URL",
            "CLOUD_CODE_URL",
        ] {
            assert!(SIGN_IN_VARS.contains(&name), "{name}");
        }
        let account = Account {
            num: 1,
            alias: None,
            profile: "haryx-agy-1".into(),
            added_at: 0,
        };
        let opts = quota_options(&account);
        for name in SIGN_IN_VARS {
            assert!(opts.env_remove.iter().any(|v| v == *name), "{name}");
        }
        let set = |k: &str| {
            opts.env
                .iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(set("AGY_CLI_DISABLE_AUTO_UPDATE"), Some("true".into()));
        assert_eq!(set(FILE_TOKENS), Some("1".into()));
        assert_eq!(set("NO_COLOR"), Some("1".into()));
    }

    #[test]
    fn finds_the_last_signed_in_email() {
        let log = "I1204 16:50:06 server_oauth.go:221] applyAuthResult: email=old@gmail.com, \
                   authMethod=consumer\nnoise a@b.c\n\
                   I1204 16:50:52 server_oauth.go:221] applyAuthResult: email=new@gmail.com, \
                   authMethod=consumer, quotaProject=";
        assert_eq!(last_email(log).as_deref(), Some("new@gmail.com"));
        assert_eq!(last_email("authenticated as x@y.z"), None);
    }

    #[test]
    fn email_comes_from_the_newest_log() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        std::fs::create_dir_all(p.join("log")).unwrap();
        std::fs::write(
            p.join("log/cli-20261204_1.log"),
            "applyAuthResult: email=first@x.com,",
        )
        .unwrap();
        std::fs::write(
            p.join("log/cli-20261204_2.log"),
            "applyAuthResult: email=second@x.com,",
        )
        .unwrap();
        assert_eq!(email_in_logs(p).as_deref(), Some("second@x.com"));
        std::fs::write(p.join("cli.log"), "applyAuthResult: email=latest@x.com,").unwrap();
        assert_eq!(email_in_logs(p).as_deref(), Some("latest@x.com"));
        assert_eq!(email_in_logs(&p.join("missing")), None);
    }

    #[test]
    fn runs_in_the_profile_with_file_tokens() {
        let account = Account {
            num: 3,
            alias: None,
            profile: "haryx-agy-3".into(),
            added_at: 0,
        };
        let (flag, (name, value)) = profile_args(&account);
        assert_eq!(flag, "--app_data_dir=haryx-agy-3");
        assert_eq!((name, value.to_str().unwrap()), (FILE_TOKENS, "1"));
    }

    #[test]
    fn installs_with_homebrew_only_on_a_mac_that_has_it() {
        let tmp = tempfile::tempdir().unwrap();
        let brew = tmp
            .path()
            .join(if cfg!(windows) { "brew.cmd" } else { "brew" });
        std::fs::write(&brew, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&brew, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = tmp.path().as_os_str();
        assert_eq!(
            install_line(Some(path), true),
            "brew install --cask antigravity-cli"
        );
        assert_eq!(install_line(Some(path), false), INSTALL_SCRIPT);
        assert_eq!(install_line(Some(OsStr::new("")), true), INSTALL_SCRIPT);
    }

    #[test]
    fn supported_from_the_tested_version() {
        assert!(is_supported("1.5.23"));
        assert!(is_supported("2.0.0"));
        assert!(!is_supported("1.5.21"));
    }
}
