//! `haryx brain init --json` prints one line, the status, which the apps decode whole.
//! Linux only: on macOS and Windows init registers a real background job with the OS.
#![cfg(target_os = "linux")]

use std::process::Command;

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = Command::new("git")
        .current_dir(dir)
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn init_json_prints_only_the_status() {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(
        &remote,
        &["init", "-q", "--bare", "--initial-branch", "main"],
    );
    let vault = dir.path().join("Vault");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::write(vault.join("Ideas.md"), "# Ideas\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_haryx"))
        .args(["brain", "init"])
        .arg(&vault)
        .arg("--repo")
        .arg(&remote)
        .arg("--json")
        .env("HOME", dir.path())
        .env("HARYX_HOME", dir.path().join("store"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "{stdout}");
    let status: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(status["configured"], true);
}
