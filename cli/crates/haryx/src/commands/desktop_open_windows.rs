//! Windows side of `haryx ai desktop open` (plan: `docs/desktop-windows-plan.md`). Electron's
//! single-instance lock is per data folder, so each account's Desktop runs next to the others:
//! nothing is ever quit. Opening a folder that already runs hands the launch to that Desktop, which
//! brings its window to the front. The launch follows `GiovanniTrevisan/claude-multi-account`:
//! `claude.exe` started by its full path with its own data and cache folders.

use std::path::{Path, PathBuf};
use std::time::Duration;

use haryx_core::spawn::{self, RunOptions};

use super::USER_DATA_FLAG;

/// Each folder runs its own Desktop: one on another folder is left alone.
pub const SIDE_BY_SIDE: bool = true;
/// The browser does not return to a Desktop opened on its own folder (hand test, 2026-12-02).
pub const SIGN_IN_HINT: &str = " If the browser does not come back to Desktop, sign in with a \
                                login code instead.";

const CACHE_FLAG: &str = "--disk-cache-dir=";
/// Chromium helpers carry `--type=renderer|gpu-process|…`; the main process has none.
const HELPER_FLAG: &str = "--type=";
/// The direct-download (Squirrel) install's launcher, under `%LOCALAPPDATA%`; it forwards its
/// arguments to the current `app-<version>\claude.exe`.
const DIRECT_INSTALL: &str = r"AnthropicClaude\claude.exe";
/// The Microsoft Store package's executable, under its install location.
const STORE_EXE: &str = r"app\claude.exe";
/// Piped output is otherwise in the OEM code page, which mangles non-ASCII profile paths.
const UTF8_OUTPUT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; ";
const POWERSHELL_TIMEOUT: Duration = Duration::from_secs(15);
const STORE_LOCATION: &str =
    "(Get-AppxPackage -Name Claude | Select-Object -First 1).InstallLocation";
/// One line per `claude.exe`: its PID, a space, its command line.
const PROCESS_LINES: &str = "Get-CimInstance Win32_Process -Filter \"Name='claude.exe'\" | \
                             ForEach-Object { \"$($_.ProcessId) $($_.CommandLine)\" }";

/// Every running Desktop process, helpers included (they carry `--user-data-dir` too): its PID and
/// command line. An error when they cannot be read.
pub fn processes() -> Result<Vec<(u32, String)>, String> {
    let listing = powershell(PROCESS_LINES)
        .map_err(|e| format!("Cannot tell whether Claude Desktop is running: {e}"))?;
    Ok(parse_process_lines(&listing))
}

fn parse_process_lines(listing: &str) -> Vec<(u32, String)> {
    listing
        .lines()
        .filter_map(|line| line.trim().split_once(' '))
        .filter_map(|(pid, rest)| Some((pid.parse().ok()?, rest.trim().to_owned())))
        .filter(|(_, line)| !line.is_empty())
        .collect()
}

/// The command lines of every running main Desktop process.
pub fn main_processes() -> Result<Vec<String>, String> {
    Ok(processes()?
        .into_iter()
        .map(|(_, line)| line)
        .filter(|line| {
            !split_command_line(line)
                .iter()
                .any(|a| a.starts_with(HELPER_FLAG))
        })
        .collect())
}

/// Whether a command line carries `--user-data-dir=<folder>` (Windows paths: case and trailing
/// separators do not matter).
pub fn runs_on(command_line: &str, folder: &Path) -> bool {
    let want = normalized(&folder.display().to_string());
    split_command_line(command_line)
        .iter()
        .filter_map(|arg| arg.strip_prefix(USER_DATA_FLAG))
        .any(|dir| normalized(dir) == want)
}

fn normalized(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Start Desktop on `folder`, next to any other Desktop.
pub fn launch(folder: &Path) -> Result<(), String> {
    let exe = locate()?;
    let mut command = std::process::Command::new(&exe);
    command
        .arg(format!("{USER_DATA_FLAG}{}", folder.display()))
        .arg(format!("{CACHE_FLAG}{}", cache_folder(folder).display()))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    detach(&mut command);
    command.spawn().map(drop).map_err(|e| {
        format!(
            "Claude Desktop could not be opened ({}): {e}",
            exe.display()
        )
    })
}

/// The same launch: Desktop's single-instance lock hands it to the Desktop already on `folder`,
/// which shows its window.
pub fn focus(folder: &Path) -> Result<(), String> {
    launch(folder)
}

/// Never called: Desktops run side by side on Windows.
pub fn quit() -> Result<(), String> {
    Ok(())
}

/// `<store>\desktop\<uuid>.cache`, next to the data folder, as the reference launcher keeps its cache.
fn cache_folder(folder: &Path) -> PathBuf {
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(".cache");
    folder.with_file_name(name)
}

/// Claude Desktop's executable, when installed (see [`locate`]).
pub fn installed() -> Option<PathBuf> {
    locate().ok()
}

/// Claude Desktop's executable: the direct-download install first, then the Microsoft Store one.
fn locate() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    if let Some(direct) = pick_executable(local.as_deref(), None, |p| p.is_file()) {
        return Ok(direct);
    }
    let store = powershell(STORE_LOCATION).ok().map(|s| s.trim().to_owned());
    pick_executable(None, store.as_deref(), |p| p.is_file()).ok_or_else(|| {
        "Claude Desktop is not installed: neither the download from claude.ai nor the \
         Microsoft Store version was found."
            .into()
    })
}

fn pick_executable(
    local_app_data: Option<&Path>,
    store_location: Option<&str>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let direct = local_app_data.map(|d| d.join(DIRECT_INSTALL));
    let store = store_location
        .filter(|s| !s.is_empty())
        .map(|s| Path::new(s).join(STORE_EXE));
    [direct, store].into_iter().flatten().find(|p| exists(p))
}

fn powershell(script: &str) -> Result<String, String> {
    let opts = RunOptions {
        timeout: Some(POWERSHELL_TIMEOUT),
        ..Default::default()
    };
    let argv = [
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        &format!("{UTF8_OUTPUT}{script}"),
    ];
    match spawn::run(&argv, &opts) {
        Ok(out) if out.success() => Ok(out.stdout),
        Ok(out) => Err(out.stderr.trim().to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(windows)]
fn detach(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(windows))]
fn detach(_command: &mut std::process::Command) {}

/// Split a Windows command line as `CommandLineToArgvW` does: the program name ends at the first
/// space outside quotes; then `2n` backslashes before a quote are `n` backslashes and the quote
/// toggles quoting, `2n+1` are `n` and a literal quote, and `""` inside quotes is a literal quote.
fn split_command_line(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = line.chars().peekable();
    // The program name: no escapes.
    let mut program = String::new();
    let mut quoted = false;
    for c in chars.by_ref() {
        match c {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => break,
            c => program.push(c),
        }
    }
    args.push(program);
    loop {
        while chars.next_if(|c| *c == ' ' || *c == '\t').is_some() {}
        if chars.peek().is_none() {
            return args;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    let mut slashes = 1;
                    while chars.next_if_eq(&'\\').is_some() {
                        slashes += 1;
                    }
                    if chars.peek() == Some(&'"') {
                        arg.extend(std::iter::repeat_n('\\', slashes / 2));
                        if slashes % 2 == 1 {
                            arg.push('"');
                            chars.next();
                        }
                    } else {
                        arg.extend(std::iter::repeat_n('\\', slashes));
                    }
                }
                '"' if quoted && chars.peek() == Some(&'"') => {
                    arg.push('"');
                    chars.next();
                }
                '"' => quoted = !quoted,
                ' ' | '\t' if !quoted => break,
                c => arg.push(c),
            }
        }
        args.push(arg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_command_line_to_argv() {
        assert_eq!(
            split_command_line(
                r#""C:\Program Files\x\claude.exe" --a "--user-data-dir=C:\Users\J D\d" b"#
            ),
            [
                r"C:\Program Files\x\claude.exe",
                "--a",
                r"--user-data-dir=C:\Users\J D\d",
                "b"
            ]
        );
        assert_eq!(
            split_command_line(r#"x.exe --user-data-dir="C:\a b\c" "q\"r" "s\\" t"#),
            ["x.exe", r"--user-data-dir=C:\a b\c", "q\"r", "s\\", "t"]
        );
        assert_eq!(split_command_line(r"x.exe  a\\b  "), ["x.exe", r"a\\b"]);
        assert_eq!(split_command_line(r#"x.exe "a""b""#), ["x.exe", "a\"b"]);
    }

    #[test]
    fn runs_on_matches_the_folder_argument_only() {
        let folder = Path::new(r"C:\Users\Me\AppData\Local\haryx\desktop\u1");
        let exe = r#""C:\Program Files\WindowsApps\Claude_1.0\app\claude.exe""#;
        assert!(runs_on(
            &format!(r"{exe} --user-data-dir=C:\users\me\AppData\Local\haryx\desktop\u1\"),
            folder
        ));
        assert!(runs_on(
            &format!(r#"{exe} "--user-data-dir=C:/Users/Me/AppData/Local/haryx/desktop/u1""#),
            folder
        ));
        assert!(!runs_on(
            &format!(r"{exe} --user-data-dir=C:\Users\Me\AppData\Local\haryx\desktop\u12"),
            folder
        ));
        assert!(!runs_on(
            &format!(r"{exe} --disk-cache-dir=C:\Users\Me\AppData\Local\haryx\desktop\u1"),
            folder
        ));
        assert!(!runs_on(exe, folder));
    }

    #[test]
    fn picks_the_direct_install_before_the_store_one() {
        let local = Path::new(r"C:\L");
        let store = r"C:\Program Files\WindowsApps\Claude_1.2_x64__h";
        let direct = local.join(DIRECT_INSTALL);
        let packaged = Path::new(store).join(STORE_EXE);
        assert_eq!(
            pick_executable(Some(local), Some(store), |_| true),
            Some(direct.clone())
        );
        assert_eq!(
            pick_executable(Some(local), Some(store), |p| p == packaged),
            Some(packaged.clone())
        );
        assert_eq!(pick_executable(None, Some(store), |_| true), Some(packaged));
        assert_eq!(
            pick_executable(Some(local), Some(""), |p| p != direct),
            None
        );
        assert_eq!(pick_executable(None, None, |_| true), None);
    }

    #[test]
    fn non_ascii_folders_match() {
        let line = r#""C:\a\claude.exe" "--user-data-dir=C:\Users\Hải\haryx\desktop\u1""#;
        assert!(runs_on(line, Path::new(r"C:\users\HẢI\haryx\desktop\u1")));
    }

    #[test]
    fn process_lines_keep_pid_and_command_line() {
        let listing = "12 \"C:\\a\\claude.exe\" --user-data-dir=C:\\d\r\n13 \r\nx y\r\n\r\n14 claude.exe --type=gpu-process\r\n";
        assert_eq!(
            parse_process_lines(listing),
            [
                (12, r#""C:\a\claude.exe" --user-data-dir=C:\d"#.to_owned()),
                (14, "claude.exe --type=gpu-process".to_owned())
            ]
        );
    }

    #[test]
    fn cache_sits_next_to_the_data_folder() {
        assert_eq!(
            cache_folder(Path::new("/s/desktop/u1")),
            PathBuf::from("/s/desktop/u1.cache")
        );
    }
}
