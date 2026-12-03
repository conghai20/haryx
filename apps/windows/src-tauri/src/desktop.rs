//! Claude Desktop per account (plan: `docs/desktop-windows-plan.md`). The CLI owns the folders and
//! the launch (`haryx ai desktop status|open`); this module keeps the UI's view of them current and
//! gives each account's Desktop windows their own taskbar button, as
//! `GiovanniTrevisan/claude-multi-account` does: a per-window AppUserModelID, relaunch command and
//! icon, set from outside because Desktop's own package cannot be changed.
//!
//! Each Desktop runs next to the others (Electron's single-instance lock is per data folder), so
//! nothing here ever quits one. The loop is idle while the setting is off.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::mascot;
use crate::state::AppState;

/// How often the loop looks for Desktop processes and new windows.
const TICK: Duration = Duration::from_secs(2);
/// `haryx ai desktop status` is read when the setting turns on or the Desktop processes change, and
/// at least this often (a sign-in changes a folder's state without starting a process).
const STATUS_EVERY: Duration = Duration::from_secs(30);
/// The relaunch argument a pinned account button starts HaryX with.
pub const RELAUNCH_FLAG: &str = "--desktop";
/// Pixel side the account icons are drawn at.
const ICON_SIDE: usize = 64;

/// One account's row of `haryx ai desktop status --json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopRow {
    pub number: i64,
    pub email: String,
    pub uuid: Option<String>,
    pub folder: Option<String>,
    #[serde(default)]
    pub folder_exists: bool,
    pub signed_in_uuid: Option<String>,
    #[serde(default)]
    pub mismatch: bool,
    /// PIDs of the Desktop processes on this folder; `None` when they could not be read.
    #[serde(default)]
    pub process_ids: Option<Vec<u32>>,
}

#[derive(Deserialize)]
struct Status {
    accounts: Vec<DesktopRow>,
}

/// The last status read, for the UI. Empty while the setting is off.
#[derive(Default)]
pub struct Desktops {
    pub rows: Mutex<Vec<DesktopRow>>,
}

/// Start the loop: watch Desktop processes, keep the status current, stamp new windows.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = Arc::clone(&app.state::<Arc<AppState>>());
        let mut stamper = taskbar::Stamper::new();
        let mut last_pids: Option<BTreeSet<u32>> = None;
        let mut last_read = Instant::now();
        loop {
            std::thread::sleep(TICK);
            let desktops = app.state::<Desktops>();
            if !state.prefs().desktop_per_account {
                if last_pids.take().is_some() {
                    set_rows(&app, &desktops, Vec::new());
                }
                continue;
            }
            let pids = taskbar::claude_pids();
            if needs_read(
                last_pids.as_ref(),
                &pids,
                &known_pids(&desktops),
                last_read.elapsed(),
            ) {
                last_read = Instant::now();
                // Set before the read: a failing read waits for STATUS_EVERY, not the next tick.
                last_pids = Some(pids);
                match read_status(&state) {
                    Ok(rows) => set_rows(&app, &desktops, rows),
                    Err(e) => log::warn!("desktop status: {e}"),
                }
            }
            let rows = desktops
                .rows
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            stamper.stamp(&targets(&state, &rows));
        }
    });
}

/// PIDs the last status tied to an account's folder.
fn known_pids(desktops: &Desktops) -> BTreeSet<u32> {
    let rows = desktops.rows.lock().unwrap_or_else(|e| e.into_inner());
    rows.iter()
        .flat_map(|r| r.process_ids.iter().flatten().copied())
        .collect()
}

/// Whether to reread the status. Claude Code is also `claude.exe`, so only a new process (which may
/// be a Desktop) or one of the known Desktop processes ending counts; a Claude Code session ending
/// waits for the periodic read.
fn needs_read(
    last: Option<&BTreeSet<u32>>,
    now: &BTreeSet<u32>,
    known: &BTreeSet<u32>,
    since: Duration,
) -> bool {
    let Some(last) = last else { return true };
    since >= STATUS_EVERY
        || now.difference(last).next().is_some()
        || known.iter().any(|p| !now.contains(p))
}

fn set_rows(app: &AppHandle, desktops: &Desktops, rows: Vec<DesktopRow>) {
    let mut current = desktops.rows.lock().unwrap_or_else(|e| e.into_inner());
    if *current != rows {
        let _ = app.emit("desktop", &rows);
        *current = rows;
    }
}

fn read_status(state: &AppState) -> Result<Vec<DesktopRow>, String> {
    let value = state.cli()?.json(&["ai", "desktop", "status", "--json"])?;
    serde_json::from_value::<Status>(value)
        .map(|s| s.accounts)
        .map_err(|e| e.to_string())
}

/// `haryx ai desktop open <email>` on a worker thread, for a pinned taskbar button's relaunch.
pub fn open_from_relaunch(app: &AppHandle, argv: &[String]) {
    let Some(email) = relaunch_account(argv) else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let state = Arc::clone(&app.state::<Arc<AppState>>());
        let result = state
            .cli()
            .and_then(|cli| cli.ok(&["ai", "desktop", "open", &email]));
        if let Err(message) = result {
            crate::notify::show(&app, "Could not open Claude Desktop", &message);
        }
    });
}

/// The account after [`RELAUNCH_FLAG`] in a launch's arguments.
fn relaunch_account(argv: &[String]) -> Option<String> {
    let at = argv.iter().position(|a| a == RELAUNCH_FLAG)?;
    argv.get(at + 1).filter(|a| !a.is_empty()).cloned()
}

/// What one account's windows are stamped with.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub pids: Vec<u32>,
    pub app_id: String,
    pub name: String,
    pub relaunch: String,
    pub icon: PathBuf,
}

/// A target for each account whose Desktop runs, with its mascot icon written to disk.
fn targets(state: &AppState, rows: &[DesktopRow]) -> Vec<Target> {
    let running: Vec<&DesktopRow> = rows
        .iter()
        .filter(|r| r.uuid.is_some() && r.process_ids.as_ref().is_some_and(|p| !p.is_empty()))
        .collect();
    if running.is_empty() {
        return Vec::new();
    }
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let accounts = state
        .accounts
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let prefs = state.prefs();
    let keys: Vec<String> = accounts.iter().map(|a| a.identity_key()).collect();
    let styles = mascot::resolve(&prefs.mascot_styles, &keys);
    let icon_dir = state.config_dir.join("desktop-icons");
    running
        .into_iter()
        .filter_map(|row| {
            let uuid = row.uuid.as_deref()?;
            let account = accounts.iter().find(|a| a.number == row.number)?;
            let style = *styles.get(&account.identity_key())?;
            let icon = write_icon(&icon_dir, uuid, style)
                .map_err(|e| log::warn!("desktop icon: {e}"))
                .ok()?;
            Some(Target {
                pids: row.process_ids.clone().unwrap_or_default(),
                app_id: app_id(uuid),
                name: format!("Claude · {}", account.display_name()),
                relaunch: relaunch_command(&exe, &row.email),
                icon,
            })
        })
        .collect()
}

/// The taskbar identity of an account's Desktop: letters, digits and dots, under 128 characters.
fn app_id(uuid: &str) -> String {
    let id: String = uuid.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    format!("HaryX.ClaudeDesktop.{id}")
}

/// What a pinned button runs: HaryX, which hands it to the running HaryX (single instance).
fn relaunch_command(exe: &Path, email: &str) -> String {
    format!(
        "\"{}\" {RELAUNCH_FLAG} \"{}\"",
        exe.display(),
        email.replace('"', "")
    )
}

/// `<dir>/<uuid>-<style>.ico`: the account's mascot, still and idle. Written once per style.
fn write_icon(dir: &Path, uuid: &str, style: mascot::Style) -> std::io::Result<PathBuf> {
    let hue = style
        .hue
        .map_or_else(|| "base".to_owned(), |h| format!("{:.3}", h));
    let file: String = format!("{uuid}-{}-{hue}.ico", style.species)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        .collect();
    let path = dir.join(file);
    if path.is_file() {
        return Ok(path);
    }
    std::fs::create_dir_all(dir)?;
    let grid = mascot::pixels(style, mascot::Pose::still(mascot::Mood::Idle));
    let scale = (ICON_SIDE / grid.len().max(1)).max(1);
    let (rgba, side) = mascot::rgba(&grid, scale);
    std::fs::write(&path, ico(&rgba, side))?;
    Ok(path)
}

/// A one-image `.ico`: a 32-bit BGRA bitmap, bottom-up, with an empty AND mask (alpha decides).
fn ico(rgba: &[u8], side: u32) -> Vec<u8> {
    let s = side as usize;
    let mask_row = s.div_ceil(32) * 4;
    let image_len = 40 + s * s * 4 + mask_row * s;
    let mut out = Vec::with_capacity(22 + image_len);
    let dim = if side >= 256 { 0 } else { side as u8 };
    // ICONDIR, then one ICONDIRENTRY.
    out.extend([0, 0, 1, 0, 1, 0]);
    out.extend([dim, dim, 0, 0]);
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend((image_len as u32).to_le_bytes());
    out.extend(22u32.to_le_bytes());
    // BITMAPINFOHEADER: the height counts the XOR bitmap and the AND mask.
    out.extend(40u32.to_le_bytes());
    out.extend((side as i32).to_le_bytes());
    out.extend((side as i32 * 2).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend([0u8; 24]);
    for row in (0..s).rev() {
        for [r, g, b, a] in rgba[row * s * 4..(row + 1) * s * 4].as_chunks::<4>().0 {
            out.extend([*b, *g, *r, *a]);
        }
    }
    out.resize(22 + image_len, 0);
    out
}

#[cfg(windows)]
mod taskbar {
    //! Win32: find Desktop processes and stamp their top-level windows.

    use std::collections::{BTreeSet, HashMap};
    use std::mem::ManuallyDrop;

    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
    use windows::Win32::Storage::EnhancedStorage::{
        PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand,
        PKEY_AppUserModel_RelaunchDisplayNameResource, PKEY_AppUserModel_RelaunchIconResource,
    };
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreForWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, HICON, ICON_BIG,
        ICON_SMALL, IMAGE_ICON, IsWindow, IsWindowVisible, LR_LOADFROMFILE, LoadImageW,
        SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETICON,
    };
    use windows::core::{BOOL, HSTRING, PWSTR};

    use super::Target;

    const BIG_ICON: i32 = 32;
    const SMALL_ICON: i32 = 16;
    const ICON_MESSAGE_TIMEOUT_MS: u32 = 200;

    /// The PIDs of every running `claude.exe`, from a process snapshot (cheap: no command lines).
    pub fn claude_pids() -> BTreeSet<u32> {
        let mut pids = BTreeSet::new();
        // SAFETY: the snapshot handle is closed below; `entry` is sized as the API requires.
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return pids;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
            while more {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if name.eq_ignore_ascii_case("claude.exe") {
                    pids.insert(entry.th32ProcessID);
                }
                more = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
        }
        pids
    }

    /// Stamps windows once each; a window that moves to another account is stamped again.
    pub struct Stamper {
        stamped: HashMap<isize, String>,
        icons: HashMap<std::path::PathBuf, (HICON, HICON)>,
    }

    impl Stamper {
        pub fn new() -> Self {
            // SAFETY: once on this thread, before any shell call; an already-initialised thread is fine.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            Stamper {
                stamped: HashMap::new(),
                icons: HashMap::new(),
            }
        }

        pub fn stamp(&mut self, targets: &[Target]) {
            // SAFETY: IsWindow only reads the handle value.
            self.stamped
                .retain(|hwnd, _| unsafe { IsWindow(Some(HWND(*hwnd as _))).as_bool() });
            if targets.is_empty() {
                return;
            }
            for (hwnd, pid) in top_level_windows() {
                let Some(target) = targets.iter().find(|t| t.pids.contains(&pid)) else {
                    continue;
                };
                if self.stamped.get(&(hwnd.0 as isize)) == Some(&target.app_id) {
                    continue;
                }
                match self.apply(hwnd, target) {
                    Ok(()) => {
                        self.stamped.insert(hwnd.0 as isize, target.app_id.clone());
                    }
                    Err(e) => log::warn!("desktop taskbar stamp: {e}"),
                }
            }
        }

        fn apply(&mut self, hwnd: HWND, target: &Target) -> windows::core::Result<()> {
            let icon = format!("{},0", target.icon.display());
            // The relaunch keys first: the shell reads them when the ID changes.
            let values = [
                (&PKEY_AppUserModel_RelaunchCommand, target.relaunch.as_str()),
                (
                    &PKEY_AppUserModel_RelaunchDisplayNameResource,
                    target.name.as_str(),
                ),
                (&PKEY_AppUserModel_RelaunchIconResource, icon.as_str()),
                (&PKEY_AppUserModel_ID, target.app_id.as_str()),
            ];
            // SAFETY: `hwnd` is a live top-level window; the property store is released on drop.
            unsafe {
                let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd)?;
                for (key, text) in values {
                    let mut wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    // SetValue copies the value, so it may point into `wide`.
                    let value = lpwstr(&mut wide);
                    store.SetValue(key, &*value)?;
                }
                store.Commit()?;
                if let Some((big, small)) = self.icon(&target.icon) {
                    // Another process's window: never wait on a busy or hung one.
                    for (size, icon) in [(ICON_BIG, big), (ICON_SMALL, small)] {
                        SendMessageTimeoutW(
                            hwnd,
                            WM_SETICON,
                            WPARAM(size as usize),
                            LPARAM(icon.0 as isize),
                            SMTO_ABORTIFHUNG,
                            ICON_MESSAGE_TIMEOUT_MS,
                            None,
                        );
                    }
                }
            }
            Ok(())
        }

        /// The icon file loaded at both sizes, kept for the app's life (windows keep using it).
        fn icon(&mut self, path: &std::path::Path) -> Option<(HICON, HICON)> {
            if let Some(pair) = self.icons.get(path) {
                return Some(*pair);
            }
            let file = HSTRING::from(path);
            let load = |side: i32| {
                // SAFETY: loads a file-backed icon; the handle is owned by this stamper.
                unsafe { LoadImageW(None, &file, IMAGE_ICON, side, side, LR_LOADFROMFILE) }
                    .ok()
                    .map(|h| HICON(h.0))
            };
            let big = load(BIG_ICON)?;
            let Some(small) = load(SMALL_ICON) else {
                // SAFETY: `big` was loaded above and is not used anywhere else.
                let _ = unsafe { DestroyIcon(big) };
                return None;
            };
            let pair = (big, small);
            self.icons.insert(path.to_path_buf(), pair);
            Some(pair)
        }
    }

    /// A `VT_LPWSTR` value borrowing `wide` (NUL-terminated); the AppUserModel keys need that type.
    ///
    /// Wrapped in `ManuallyDrop` because `PROPVARIANT`'s own `Drop` runs `PropVariantClear`, which
    /// would `CoTaskMemFree` the borrowed buffer; `wide` then frees it again (a heap-corruption
    /// crash, `0xc0000374`, on the first window stamped). Never unwrap it.
    fn lpwstr(wide: &mut [u16]) -> ManuallyDrop<PROPVARIANT> {
        ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_LPWSTR,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        pwszVal: PWSTR(wide.as_mut_ptr()),
                    },
                }),
            },
        })
    }

    /// Visible, unowned top-level windows and their process IDs: the ones with a taskbar button.
    fn top_level_windows() -> Vec<(HWND, u32)> {
        unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
            // SAFETY: `data` is the Vec passed to EnumWindows below, alive for the call.
            unsafe {
                let list = &mut *(data.0 as *mut Vec<(HWND, u32)>);
                let unowned = GetWindow(hwnd, GW_OWNER).is_err();
                if IsWindowVisible(hwnd).as_bool() && unowned {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    list.push((hwnd, pid));
                }
            }
            true.into()
        }
        let mut list: Vec<(HWND, u32)> = Vec::new();
        // SAFETY: the callback only pushes into `list`, which outlives the call.
        let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut list as isize)) };
        list
    }
}

#[cfg(not(windows))]
mod taskbar {
    //! Other systems (tests, development builds): no Desktop processes, nothing to stamp.

    use std::collections::BTreeSet;

    use super::Target;

    pub fn claude_pids() -> BTreeSet<u32> {
        BTreeSet::new()
    }

    pub struct Stamper;

    impl Stamper {
        pub fn new() -> Self {
            Stamper
        }

        pub fn stamp(&mut self, _targets: &[Target]) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_status_contract() {
        let value: Status = serde_json::from_str(
            r#"{"accounts":[{"number":1,"email":"a@x.com","alias":"","uuid":"u-1","folder":"C:\\s\\desktop\\u-1",
            "folderExists":true,"signedInUuid":"u-1","mismatch":false,"processIds":[12,13]},
            {"number":2,"email":"b@x.com","alias":null,"uuid":null,"folder":null,"folderExists":false,
            "signedInUuid":null,"mismatch":false,"processIds":null}]}"#,
        )
        .unwrap();
        assert_eq!(value.accounts[0].process_ids, Some(vec![12, 13]));
        assert!(value.accounts[0].folder_exists);
        assert_eq!(value.accounts[1].process_ids, None);
    }

    #[test]
    fn relaunch_names_the_account_after_the_flag() {
        let argv = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            relaunch_account(&argv(&["HaryX.exe", "--desktop", "a@x.com"])),
            Some("a@x.com".into())
        );
        assert_eq!(relaunch_account(&argv(&["HaryX.exe"])), None);
        assert_eq!(relaunch_account(&argv(&["HaryX.exe", "--desktop"])), None);
        assert_eq!(
            relaunch_command(Path::new(r"C:\P\HaryX.exe"), "a\"@x.com"),
            r#""C:\P\HaryX.exe" --desktop "a@x.com""#
        );
    }

    #[test]
    fn app_id_keeps_letters_and_digits_only() {
        assert_eq!(
            app_id("ced206c6-368d-4657-8020-a9f83410f06a"),
            "HaryX.ClaudeDesktop.ced206c6368d465780 20a9f83410f06a".replace(' ', "")
        );
    }

    #[test]
    fn claude_code_ending_does_not_reread_the_status() {
        let set = |p: &[u32]| p.iter().copied().collect::<BTreeSet<u32>>();
        let soon = Duration::from_secs(1);
        let (last, known) = (set(&[1, 2, 3]), set(&[1]));
        assert!(needs_read(None, &set(&[]), &known, soon));
        assert!(
            !needs_read(Some(&last), &set(&[1, 2]), &known, soon),
            "Claude Code ended"
        );
        assert!(
            needs_read(Some(&last), &set(&[1, 2, 3, 4]), &known, soon),
            "new process"
        );
        assert!(
            needs_read(Some(&last), &set(&[2, 3]), &known, soon),
            "Desktop ended"
        );
        assert!(needs_read(Some(&last), &last, &known, STATUS_EVERY));
    }

    #[test]
    fn ico_is_one_32_bit_bottom_up_image() {
        // 2×2: top-left red, bottom-right blue, the rest clear.
        let mut rgba = vec![0u8; 16];
        rgba[..4].copy_from_slice(&[255, 0, 0, 255]);
        rgba[12..].copy_from_slice(&[0, 0, 255, 255]);
        let out = ico(&rgba, 2);
        assert_eq!(&out[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!((out[6], out[7]), (2, 2));
        let size = u32::from_le_bytes(out[14..18].try_into().unwrap()) as usize;
        assert_eq!(out.len(), 22 + size);
        assert_eq!(size, 40 + 16 + 4 * 2);
        assert_eq!(i32::from_le_bytes(out[30..34].try_into().unwrap()), 4);
        let pixels = &out[62..78];
        // The bottom row first: clear, then blue as BGRA.
        assert_eq!(&pixels[4..8], &[255, 0, 0, 255]);
        // Then the top row: red as BGRA.
        assert_eq!(&pixels[8..12], &[0, 0, 255, 255]);
    }

    #[test]
    fn icons_are_written_once_per_style() {
        let dir = tempfile::tempdir().unwrap();
        let style = mascot::Style {
            species: 0,
            hue: None,
        };
        let first = write_icon(dir.path(), "u-1", style).unwrap();
        assert_eq!(write_icon(dir.path(), "u-1", style).unwrap(), first);
        let other = write_icon(
            dir.path(),
            "u-1",
            mascot::Style {
                species: 0,
                hue: Some(0.5),
            },
        )
        .unwrap();
        assert_ne!(other, first);
        let bytes = std::fs::read(&first).unwrap();
        assert_eq!(&bytes[..4], &[0, 0, 1, 0]);
    }
}
