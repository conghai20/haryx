//! Which `haryx` a new terminal runs, and putting the bundled copy first on the user's PATH.
//!
//! The installer adds `<install>\bin` to the user PATH (`installer-hooks.nsh`); this shows whether
//! that still wins, since the entry can be removed and an npm, cargo or winget `haryx` can come
//! earlier. The user PATH is edited the way the installer does it: read unexpanded, written back as
//! REG_EXPAND_SZ, so entries like `%USERPROFILE%\bin` survive.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tauri::AppHandle;

/// The extensions cmd.exe tries, in its default PATHEXT order.
#[cfg(windows)]
const EXTS: &[&str] = &[".com", ".exe", ".bat", ".cmd"];
#[cfg(not(windows))]
const EXTS: &[&str] = &[""];

/// The first `haryx<ext>` that is a file, trying each extension in order within a folder before the
/// next folder, as cmd.exe does.
pub fn first_on_path(dirs: &[PathBuf], exts: &[&str]) -> Option<PathBuf> {
    dirs.iter()
        .flat_map(|dir| exts.iter().map(move |ext| dir.join(format!("haryx{ext}"))))
        .find(|p| p.is_file())
}

/// A PATH entry compared the way Windows does: no surrounding quotes, case and trailing `\` ignored.
fn entry_key(entry: &str) -> String {
    entry
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
}

/// `old` with `dir` first and nowhere else; empty entries dropped, every other entry kept as written.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows-only `put_first`
pub fn with_dir_first(old: &str, dir: &str) -> String {
    let key = entry_key(dir);
    std::iter::once(dir)
        .chain(
            old.split(';')
                .filter(|e| !e.trim().is_empty() && entry_key(e) != key),
        )
        .collect::<Vec<_>>()
        .join(";")
}

/// A folder in the form two spellings of it share: canonical when it exists, then compared as a PATH
/// entry.
fn dir_key(dir: &Path) -> String {
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    entry_key(&dir.to_string_lossy())
}

/// Whether `runs` (the haryx a new terminal finds) is the copy in `bundled_dir`.
pub fn is_ours(bundled_dir: &Path, runs: &Path) -> bool {
    runs.parent()
        .is_some_and(|parent| dir_key(parent) == dir_key(bundled_dir))
}

/// The bundled haryx, the one a new terminal runs, and whether they are the same.
#[tauri::command]
pub fn terminal_command(app: AppHandle) -> Result<Value, String> {
    let bundled_dir = crate::commands::bundled_bin(&app);
    let bundled = bundled_dir
        .as_ref()
        .map(|d| d.join(crate::cli::program_name()))
        .filter(|p| p.is_file());
    let runs = first_on_path(&new_terminal_path()?, EXTS);
    let ours =
        matches!((&bundled_dir, &runs), (Some(d), Some(r)) if bundled.is_some() && is_ours(d, r));
    Ok(json!({
        "bundled": bundled.map(|p| p.display().to_string()),
        "runs": runs.map(|p| p.display().to_string()),
        "ours": ours,
    }))
}

/// Put the bundled haryx's folder first on the user PATH.
#[tauri::command]
pub fn add_to_path(app: AppHandle) -> Result<(), String> {
    let dir = crate::commands::bundled_bin(&app)
        .filter(|d| d.join(crate::cli::program_name()).is_file())
        .ok_or("This build has no bundled haryx")?;
    put_first(&dir)
}

/// PATH as a terminal opened now sees it: Machine, then User, both expanded.
#[cfg(windows)]
fn new_terminal_path() -> Result<Vec<PathBuf>, String> {
    let value = powershell(
        "[Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + \
         [Environment]::GetEnvironmentVariable('Path', 'User')",
        &[],
    )?;
    Ok(value
        .split(';')
        .map(|e| e.trim().trim_matches('"'))
        .filter(|e| !e.is_empty())
        .map(PathBuf::from)
        .collect())
}

/// Elsewhere (tests, a macOS build): this process's PATH.
#[cfg(not(windows))]
fn new_terminal_path() -> Result<Vec<PathBuf>, String> {
    Ok(std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default())
}

#[cfg(windows)]
fn put_first(dir: &Path) -> Result<(), String> {
    const READ: &str = "$k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment'); \
        [string]$k.GetValue('Path', '', 'DoNotExpandEnvironmentNames')";
    // The value goes through an environment variable, never the command text: a quote in a user
    // name cannot break it.
    const WRITE: &str = "$k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment'); \
        $k.SetValue('Path', $env:HARYX_PATH, 'ExpandString')";
    let old = powershell(READ, &[])?;
    let new = with_dir_first(&old, &dir.to_string_lossy());
    powershell(WRITE, &[("HARYX_PATH", new.as_str())])?;
    broadcast_environment();
    Ok(())
}

#[cfg(not(windows))]
fn put_first(_dir: &Path) -> Result<(), String> {
    Err("Windows only".into())
}

/// Run a PowerShell script hidden and return its stdout (UTF-8, BOM and trailing newline trimmed).
#[cfg(windows)]
fn powershell(script: &str, env: &[(&str, &str)]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; {script}");
    let out = std::process::Command::new(crate::updater::powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", script.as_str()])
        .envs(env.iter().copied())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("cannot start PowerShell: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("PowerShell failed: {}", err.trim()));
    }
    // Strict: a PATH misread here would be written back mangled.
    let text = String::from_utf8(out.stdout).map_err(|_| "PowerShell's answer was not UTF-8")?;
    Ok(text
        .trim_start_matches('\u{feff}')
        .trim_end_matches(['\r', '\n'])
        .to_string())
}

/// Tell Explorer the environment changed, so terminals opened from now on see the new PATH.
#[cfg(windows)]
fn broadcast_environment() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };
    const TIMEOUT_MS: u32 = 5000;
    let area: Vec<u16> = "Environment".encode_utf16().chain([0]).collect();
    let mut result = 0usize;
    // SAFETY: `area` is a NUL-terminated UTF-16 string and `result` a usize, both outliving the call.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            area.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            TIMEOUT_MS,
            &raw mut result,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_on_path_tries_each_extension_in_a_folder_before_the_next() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::write(a.path().join("haryx.cmd"), "").unwrap();
        std::fs::write(b.path().join("haryx.exe"), "").unwrap();
        let dirs = [a.path().to_path_buf(), b.path().to_path_buf()];
        assert_eq!(
            first_on_path(&dirs, &[".exe", ".cmd"]),
            Some(a.path().join("haryx.cmd"))
        );
        std::fs::write(a.path().join("haryx.exe"), "").unwrap();
        assert_eq!(
            first_on_path(&dirs, &[".exe", ".cmd"]),
            Some(a.path().join("haryx.exe"))
        );
    }

    #[test]
    fn first_on_path_skips_folders_and_missing_dirs() {
        let a = tempfile::tempdir().unwrap();
        std::fs::create_dir(a.path().join("haryx.exe")).unwrap();
        let dirs = [a.path().to_path_buf(), a.path().join("missing")];
        assert_eq!(first_on_path(&dirs, &[".exe"]), None);
    }

    #[test]
    fn with_dir_first_prepends_into_an_empty_path() {
        assert_eq!(with_dir_first("", r"C:\HaryX\bin"), r"C:\HaryX\bin");
        assert_eq!(with_dir_first(";;", r"C:\HaryX\bin"), r"C:\HaryX\bin");
    }

    #[test]
    fn with_dir_first_moves_an_existing_entry_to_the_front() {
        let old = r"C:\npm;c:\haryx\BIN\;C:\cargo\bin;;C:\HaryX\bin";
        assert_eq!(
            with_dir_first(old, r"C:\HaryX\bin"),
            r"C:\HaryX\bin;C:\npm;C:\cargo\bin"
        );
    }

    #[test]
    fn with_dir_first_keeps_unexpanded_entries_as_written() {
        let old = r"%USERPROFILE%\bin;%APPDATA%\npm";
        assert_eq!(
            with_dir_first(old, r"C:\HaryX\bin"),
            r"C:\HaryX\bin;%USERPROFILE%\bin;%APPDATA%\npm"
        );
    }

    #[test]
    fn is_ours_compares_the_folder_not_the_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("haryx.exe");
        std::fs::write(&exe, "").unwrap();
        assert!(is_ours(dir.path(), &exe));
        let trailing = PathBuf::from(format!("{}/", dir.path().display()));
        assert!(is_ours(&trailing, &exe));
        let other = tempfile::tempdir().unwrap();
        assert!(!is_ours(other.path(), &exe));
    }

    #[test]
    fn is_ours_ignores_case_for_missing_folders() {
        assert!(is_ours(
            Path::new("/no-such/HaryX/bin"),
            Path::new("/no-such/haryx/BIN/haryx.exe")
        ));
    }
}
