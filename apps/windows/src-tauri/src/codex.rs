//! Codex CLI accounts in the background (docs/codex-plan.md, Windows app): the alerts on each poll,
//! and repair. A running Codex session can write the previous account's refreshed sign-in back into
//! `auth.json` (or `secrets\codex_auth.age`) after a switch; HaryX watches both files and runs
//! `haryx ai --provider codex repair`, which puts the active account back, then says so.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::models::{CodexAccount, CodexList, CodexRepair};
use crate::rules::{self, Dedupe, Notice};
use crate::state::AppState;

/// Every Codex command starts with these words.
pub const CODEX: [&str; 3] = ["ai", "--provider", "codex"];
/// The live sign-in's files under `CODEX_HOME`: the file store, and the Secrets keyring layout
/// (Windows' default for `keyring`/`auto`).
pub const LIVE_FILES: [&str; 2] = ["auth.json", "secrets/codex_auth.age"];
/// Codex writes `auth.json` through a temp file and a rename: wait for the burst to settle.
const SETTLE: Duration = Duration::from_millis(750);
/// How long to wait before watching again when `CODEX_HOME` is missing or the watch failed.
const RETRY: Duration = Duration::from_secs(60);
/// The event the Codex pane and the flyout reload on: a new list, or a repair.
pub const CODEX_EVENT: &str = "codex-changed";
/// The event with each `repair --json` result, so the pane can offer to save an unknown sign-in.
pub const CODEX_REPAIR_EVENT: &str = "codex-repair";

/// The last Codex list and the notices already shown; separate from Claude's.
#[derive(Default)]
pub struct CodexWatch {
    previous: Mutex<Option<Vec<CodexAccount>>>,
    dedupe: Mutex<Dedupe>,
}

/// `CODEX_HOME` as Codex resolves it: the variable when set, else `%USERPROFILE%\.codex`.
pub fn codex_home(codex_home: Option<&str>, user_profile: Option<&Path>) -> Option<PathBuf> {
    codex_home
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| user_profile.map(|p| p.join(".codex")))
}

fn current_home() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    codex_home(
        std::env::var("CODEX_HOME").ok().as_deref(),
        profile.as_deref(),
    )
}

/// Whether a change reported under `CODEX_HOME` (a path relative to it, either separator) is one
/// of the live sign-in's files. (Non-Windows builds compare modified times instead.)
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_live_file(relative: &str) -> bool {
    let normal = relative.replace('\\', "/").to_ascii_lowercase();
    LIVE_FILES.iter().any(|f| normal == *f)
}

/// Start the watcher and the poll. Both end with the app.
pub fn start(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || poll_loop(&handle));
    let handle = app.clone();
    std::thread::spawn(move || watch_loop(&handle));
}

/// On every refresh interval: repair, then the list and its alerts.
fn poll_loop(app: &AppHandle) {
    loop {
        tick(app);
        let interval = app.state::<Arc<AppState>>().prefs().refresh_interval();
        std::thread::sleep(interval);
    }
}

fn watch_loop(app: &AppHandle) {
    loop {
        let Some(home) = current_home().filter(|h| h.is_dir()) else {
            std::thread::sleep(RETRY);
            continue;
        };
        let on_change = || {
            std::thread::sleep(SETTLE);
            if repair(app) {
                tick(app);
            }
        };
        if let Err(e) = watch::run(&home, &on_change) {
            log::warn!("watching {} failed: {e}", home.display());
        }
        std::thread::sleep(RETRY);
    }
}

fn names(list: Option<&[CodexAccount]>) -> impl Fn(i64) -> String + '_ {
    move |num| {
        list.and_then(|l| l.iter().find(|a| a.num == num))
            .map_or_else(|| format!("Account {num}"), CodexAccount::display_name)
    }
}

/// `repair --json`; shows the plan's notice when it put the active account back. True when the
/// live sign-in changed hands (reinstalled or adopted), so the list is worth reading again.
fn repair(app: &AppHandle) -> bool {
    let state = app.state::<Arc<AppState>>();
    let Ok(cli) = state.cli() else { return false };
    let args: Vec<&str> = CODEX.iter().copied().chain(["repair", "--json"]).collect();
    let Ok(value) = cli.json(&args) else {
        return false;
    };
    let Ok(repair) = serde_json::from_value::<CodexRepair>(value["repair"].clone()) else {
        return false;
    };
    let _ = app.emit(CODEX_REPAIR_EVENT, value["repair"].clone());
    let watch = app.state::<CodexWatch>();
    let previous = watch
        .previous
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if let Some(notice) =
        rules::codex_repair_notice(&repair, names(previous.as_deref()), jiff::Timestamp::now())
    {
        show(app, vec![notice]);
    }
    let changed = matches!(repair.result.as_str(), "reinstalled" | "adopted");
    if changed {
        let _ = app.emit(CODEX_EVENT, Value::Null);
    }
    changed
}

/// `repair --json` for the pages, before their feed read of Codex: that read repairs too, but
/// silently, so without this a put-back would never be announced.
#[tauri::command]
pub async fn codex_repair(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        repair(&app);
    })
    .await
    .map_err(|e| e.to_string())
}

/// One poll: repair first (`list --json` repairs too, but silently), then the list and its alerts.
fn tick(app: &AppHandle) {
    repair(app);
    let state = app.state::<Arc<AppState>>();
    let Ok(cli) = state.cli() else { return };
    let args: Vec<&str> = CODEX.iter().copied().chain(["list", "--json"]).collect();
    let Ok(value) = cli.json(&args) else { return };
    let Ok(list) = serde_json::from_value::<CodexList>(value.clone()) else {
        return;
    };
    let watch = app.state::<CodexWatch>();
    let previous = watch
        .previous
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(list.accounts.clone());
    // With no earlier list (a launch) there is no switch to announce; levels still are.
    let notices = rules::codex_notices(
        &previous.unwrap_or_default(),
        &list.accounts,
        jiff::Timestamp::now(),
    );
    show(app, notices);
    let _ = app.emit(CODEX_EVENT, value);
}

fn show(app: &AppHandle, notices: Vec<Notice>) {
    let fresh = app
        .state::<CodexWatch>()
        .dedupe
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .fresh(notices);
    let prefs = app.state::<Arc<AppState>>().prefs();
    for notice in fresh.into_iter().filter(|n| prefs.notifies(n.category)) {
        crate::notify::show(app, &notice.title, &notice.body);
    }
}

/// `ReadDirectoryChangesW` on `CODEX_HOME` and its subtree (for `secrets\`), calling `on_change`
/// when a live sign-in file is written, created or renamed into place.
#[cfg(windows)]
mod watch {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
        FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
    };

    /// Room for many notifications per call; Codex's write is a handful.
    const BUFFER: usize = 16 * 1024;

    pub fn run(home: &Path, on_change: &dyn Fn()) -> Result<(), String> {
        let wide: Vec<u16> = home.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call; the handle is closed below.
        let dir = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if dir == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // u32-aligned, as FILE_NOTIFY_INFORMATION needs.
        let mut buffer = vec![0u32; BUFFER / 4];
        let result = loop {
            let mut returned = 0u32;
            // SAFETY: a synchronous call on a directory handle into a buffer we own.
            let ok = unsafe {
                ReadDirectoryChangesW(
                    dir,
                    buffer.as_mut_ptr().cast(),
                    BUFFER as u32,
                    1,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_LAST_WRITE
                        | FILE_NOTIFY_CHANGE_SIZE,
                    &mut returned,
                    std::ptr::null_mut(),
                    None,
                )
            };
            if ok == 0 {
                break Err(std::io::Error::last_os_error().to_string());
            }
            // Zero bytes: the buffer overflowed and the changes were lost; check anyway.
            if returned == 0
                || names(&buffer, returned as usize)
                    .iter()
                    .any(|n| super::is_live_file(n))
            {
                on_change();
            }
        };
        // SAFETY: `dir` is a handle CreateFileW returned.
        unsafe { CloseHandle(dir) };
        result
    }

    /// The relative names in one ReadDirectoryChangesW result.
    fn names(buffer: &[u32], len: usize) -> Vec<String> {
        let bytes = buffer.as_ptr().cast::<u8>();
        let mut out = Vec::new();
        let mut offset = 0usize;
        while offset + std::mem::size_of::<FILE_NOTIFY_INFORMATION>() <= len {
            // SAFETY: the system wrote a chain of FILE_NOTIFY_INFORMATION records within `len`.
            let info = unsafe { &*bytes.add(offset).cast::<FILE_NOTIFY_INFORMATION>() };
            let chars = info.FileNameLength as usize / 2;
            // SAFETY: FileName holds FileNameLength bytes of UTF-16 inside the buffer.
            let name = unsafe { std::slice::from_raw_parts(info.FileName.as_ptr(), chars) };
            out.push(String::from_utf16_lossy(name));
            if info.NextEntryOffset == 0 {
                break;
            }
            offset += info.NextEntryOffset as usize;
        }
        out
    }
}

/// Elsewhere (development builds on macOS and Linux): the files' modified times, every few seconds.
#[cfg(not(windows))]
mod watch {
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    const INTERVAL: Duration = Duration::from_secs(3);

    pub fn run(home: &Path, on_change: &dyn Fn()) -> Result<(), String> {
        let stamp = || -> Vec<Option<SystemTime>> {
            super::LIVE_FILES
                .iter()
                .map(|f| {
                    std::fs::metadata(home.join(f))
                        .and_then(|m| m.modified())
                        .ok()
                })
                .collect()
        };
        let mut seen = stamp();
        loop {
            std::thread::sleep(INTERVAL);
            let now = stamp();
            if now != seen {
                seen = now;
                on_change();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_home_prefers_the_variable_then_the_profile() {
        let profile = Path::new(r"C:\Users\ann");
        assert_eq!(
            codex_home(Some(r"D:\codex"), Some(profile)),
            Some(PathBuf::from(r"D:\codex"))
        );
        assert_eq!(
            codex_home(Some("  "), Some(profile)),
            Some(profile.join(".codex"))
        );
        assert_eq!(
            codex_home(None, Some(profile)),
            Some(profile.join(".codex"))
        );
        assert_eq!(codex_home(None, None), None);
    }

    #[test]
    fn only_the_live_sign_in_files_trigger_a_repair() {
        assert!(is_live_file("auth.json"));
        assert!(is_live_file("AUTH.JSON"));
        assert!(is_live_file(r"secrets\codex_auth.age"));
        assert!(is_live_file("secrets/codex_auth.age"));
        assert!(!is_live_file("auth.json.tmp"));
        assert!(!is_live_file(r"sessions\2026\12\07\rollout-x.jsonl"));
        assert!(!is_live_file("history.jsonl"));
    }

    #[test]
    fn notices_name_accounts_from_the_last_list() {
        let list: CodexList = serde_json::from_str(include_str!(
            "../../../../packages/contracts/haryx/accounts-codex.json"
        ))
        .unwrap();
        let name = names(Some(&list.accounts));
        assert_eq!(name(1), "home");
        assert_eq!(name(2), "Account 2");
        assert_eq!(name(9), "Account 9");
        assert_eq!(names(None)(1), "Account 1");
    }
}
