//! `haryxw` on Windows: no program it leads to may open a console window.
#![cfg(all(windows, feature = "windowless"))]

use std::io::Write;
use std::process::{Command, Stdio};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetConsoleWindow() -> *mut std::ffi::c_void;
}

/// Not a check by itself: the program the test below has haryx start.
#[test]
#[ignore = "run by programs_started_in_the_background_have_no_console_window"]
fn console_probe() {
    // SAFETY: no arguments and no preconditions.
    let window = unsafe { GetConsoleWindow() };
    println!("console-window={}", !window.is_null());
}

#[test]
fn programs_started_in_the_background_have_no_console_window() {
    // Arrange: a statusline command is a program haryx starts and whose output it prints.
    let home = tempfile::tempdir().unwrap();
    let claude = home.path().join("claude");
    std::fs::create_dir_all(&claude).unwrap();
    let probe = format!(
        "{} console_probe --exact --ignored --nocapture",
        std::env::current_exe().unwrap().display()
    );
    let settings = serde_json::json!({"statusLine": {"type": "command", "command": probe}});
    std::fs::write(claude.join("settings.json"), settings.to_string()).unwrap();
    let command = |exe: &str| {
        let mut c = Command::new(exe);
        c.env("HARYX_HOME", home.path().join("store"))
            .env("CLAUDE_CONFIG_DIR", &claude)
            .env("PATH", ""); // no Git Bash, so the statusline runs in cmd
        c
    };
    let installed = command(env!("CARGO_BIN_EXE_haryx"))
        .args(["ai", "statusline", "install"])
        .output()
        .unwrap();
    assert!(installed.status.success(), "{installed:?}");

    // Act
    let mut child = command(env!("CARGO_BIN_EXE_haryxw"))
        .args(["ai", "statusline", "run"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"{}").unwrap();
    let out = child.wait_with_output().unwrap();

    // Assert
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("console-window=false"), "{text}");
}

#[test]
fn the_exit_code_comes_back() {
    let out = Command::new(env!("CARGO_BIN_EXE_haryxw"))
        .args(["list", "--status"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}
