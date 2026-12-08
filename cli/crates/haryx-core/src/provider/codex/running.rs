//! Whether Codex is running: the CLI (`codex`, often `codex app-server` under the VS Code
//! extension) or the Codex app (`Codex.app`, `OpenAI.Codex_*` on Windows). A running Codex keeps
//! its sign-in in memory, so a switch only reaches sessions started after it.

use std::time::Duration;

const PS_TIMEOUT: Duration = Duration::from_secs(5);

/// The Codex processes running now, by name (`codex`, `Codex`), each once.
pub fn running() -> Vec<String> {
    let mut names: Vec<String> = process_paths()
        .iter()
        .filter_map(|p| codex_name(p))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The name to report when `path` (a process's executable, or its bare name) is Codex.
pub fn codex_name(path: &str) -> Option<String> {
    let path = path.trim();
    if path.contains("Codex.app/") || path.contains("OpenAI.Codex_") {
        return Some("Codex app".into());
    }
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let lower = base.to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    (stem == "codex").then(|| "codex".into())
}

/// The executable of every process this user can see.
#[cfg(unix)]
fn process_paths() -> Vec<String> {
    let opts = crate::spawn::RunOptions {
        timeout: Some(PS_TIMEOUT),
        ..Default::default()
    };
    match crate::spawn::run(&["ps", "-A", "-o", "comm="], &opts) {
        Ok(out) => out.stdout.lines().map(str::to_owned).collect(),
        Err(e) => {
            log::debug!("ps failed: {e}");
            Vec::new()
        }
    }
}

#[cfg(windows)]
fn process_paths() -> Vec<String> {
    let _ = PS_TIMEOUT;
    processes().into_iter().map(|(_, exe)| exe).collect()
}

/// Every process this user can see: `(pid, executable name)`.
#[cfg(windows)]
pub(crate) fn processes() -> Vec<(u32, String)> {
    win::processes()
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    pub fn processes() -> Vec<(u32, String)> {
        let mut names = Vec::new();
        // SAFETY: a snapshot handle is checked before use and closed once; the entry is sized as
        // the API requires before the first call.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return names;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snapshot, &mut entry) != 0;
            while ok {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                names.push((
                    entry.th32ProcessID,
                    String::from_utf16_lossy(&entry.szExeFile[..len]),
                ));
                ok = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::codex_name;

    #[test]
    fn knows_the_cli_and_the_app_and_nothing_else() {
        assert_eq!(codex_name("codex").as_deref(), Some("codex"));
        assert_eq!(
            codex_name("/opt/homebrew/lib/node_modules/@openai/codex/bin/codex").as_deref(),
            Some("codex")
        );
        assert_eq!(codex_name("codex.exe").as_deref(), Some("codex"));
        assert_eq!(
            codex_name("/Applications/Codex.app/Contents/MacOS/Codex").as_deref(),
            Some("Codex app")
        );
        assert_eq!(
            codex_name(r"C:\Program Files\WindowsApps\OpenAI.Codex_1.0\Codex.exe").as_deref(),
            Some("Codex app")
        );
        assert_eq!(codex_name("codex-helper"), None);
        assert_eq!(codex_name("/usr/bin/vim"), None);
        assert_eq!(codex_name("haryx"), None);
    }
}
