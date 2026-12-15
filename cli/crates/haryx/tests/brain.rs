//! `haryx brain init --json` end to end, on a bare repository on disk. Linux only: on macOS and
//! Windows `init` installs the background job with the real `launchctl` / `schtasks`, under the
//! same label as the user's own.
#![cfg(target_os = "linux")]

use std::process::{Command, Stdio};

use serde_json::Value;

/// The apps read `init --json` as one status document: anything else printed to stdout before it
/// (the schedule's or the agents' own `{"ok": true}` answers) makes the macOS app show the status
/// itself as the error.
#[test]
fn init_json_prints_only_the_status() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let repo = home.join("remote.git");
    let made = Command::new("git")
        .args(["init", "-q", "--bare", "--initial-branch", "main"])
        .arg(&repo)
        .status()
        .unwrap();
    assert!(made.success());

    let vault = home.join("Vault");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::write(vault.join("Ideas.md"), "# Ideas\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_haryx"))
        .args(["brain", "init"])
        .arg(&vault)
        .arg("--repo")
        .arg(&repo)
        .arg("--json")
        .env("HOME", home)
        .env("HARYX_HOME", home.join("store"))
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("GEMINI_CLI_HOME")
        .env_remove("COPILOT_HOME")
        .stdin(Stdio::null())
        .output()
        .unwrap();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    let status: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("stdout is not one JSON document ({e}): {stdout}"));
    assert_eq!(status["configured"], true, "{status}");
}
