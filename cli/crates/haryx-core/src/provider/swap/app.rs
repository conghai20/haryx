//! Finding, quitting and reopening a tool's editor app, and finding its running CLI sessions.
//!
//! A quit is polite (as ⌘Q or closing the window does), never a force-kill, so the app saves its
//! state; HaryX then waits for it to go before touching its sign-in.

use std::time::{Duration, Instant};

use super::tool::AppInfo;
use crate::error::{Error, Result};

/// How long a polite quit may take before the switch gives up.
const QUIT_WAIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(250);
#[cfg(unix)]
const PS_TIMEOUT: Duration = Duration::from_secs(5);

/// What the swap flow does with processes. [`SystemApps`] on a real machine.
pub trait AppControl: Send + Sync {
    /// The pids of running processes named any of `names`.
    fn pids(&self, names: &[&str]) -> Vec<u32>;
    /// Ask the app to quit and wait until `pids` are gone.
    fn quit(&self, app: &AppInfo, pids: &[u32]) -> Result<()>;
    /// Start the app again.
    fn open(&self, app: &AppInfo) -> Result<()>;
}

/// Whether a process path or name is one of `names`: its basename, without `.exe`, ignoring case.
pub fn matches(path: &str, names: &[&str]) -> bool {
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let lower = base.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    names.iter().any(|n| n.eq_ignore_ascii_case(stem))
}

/// The pids in a `(pid, path)` listing whose process is one of `names`, never this process.
pub fn pids_in(listing: &[(u32, String)], names: &[&str]) -> Vec<u32> {
    let me = std::process::id();
    let mut pids: Vec<u32> = listing
        .iter()
        .filter(|(pid, path)| *pid != me && matches(path, names))
        .map(|(pid, _)| *pid)
        .collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}

/// The processes this user can see: `(pid, executable)`.
#[cfg(unix)]
fn processes() -> Vec<(u32, String)> {
    let opts = crate::spawn::RunOptions {
        timeout: Some(PS_TIMEOUT),
        ..Default::default()
    };
    match crate::spawn::run(&["ps", "-A", "-o", "pid=,comm="], &opts) {
        Ok(out) => out
            .stdout
            .lines()
            .filter_map(|l| {
                let (pid, comm) = l.trim().split_once(' ')?;
                Some((pid.parse().ok()?, comm.trim().to_owned()))
            })
            .collect(),
        Err(e) => {
            log::debug!("ps failed: {e}");
            Vec::new()
        }
    }
}

#[cfg(windows)]
fn processes() -> Vec<(u32, String)> {
    crate::provider::codex::running::processes()
}

/// The real processes and apps.
pub struct SystemApps;

impl SystemApps {
    fn wait_gone(&self, app: &AppInfo, pids: &[u32]) -> Result<()> {
        let deadline = Instant::now() + QUIT_WAIT;
        while Instant::now() < deadline {
            let left = self.pids(app.processes);
            if !pids.iter().any(|p| left.contains(p)) {
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
        Err(Error::Switch(format!(
            "{} did not quit; close it and try again",
            app.name
        )))
    }
}

impl AppControl for SystemApps {
    fn pids(&self, names: &[&str]) -> Vec<u32> {
        if names.is_empty() {
            return Vec::new();
        }
        pids_in(&processes(), names)
    }

    fn quit(&self, app: &AppInfo, pids: &[u32]) -> Result<()> {
        ask_to_quit(app, pids)?;
        self.wait_gone(app, pids)
    }

    fn open(&self, app: &AppInfo) -> Result<()> {
        let argv: Vec<&str> = match (cfg!(target_os = "macos"), app.mac_bundle) {
            (true, Some(bundle)) => vec!["/usr/bin/open", "-b", bundle],
            _ => app.launch.to_vec(),
        };
        let Some((program, args)) = argv.split_first() else {
            return Err(Error::Switch(format!(
                "HaryX does not know how to start {}; open it yourself",
                app.name
            )));
        };
        std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(drop)
            .map_err(|e| Error::Switch(format!("could not start {}: {e}", app.name)))
    }
}

/// The polite quit: AppleScript `quit` on macOS, `taskkill` without `/F` (a close request) on
/// Windows, SIGTERM elsewhere.
fn ask_to_quit(app: &AppInfo, pids: &[u32]) -> Result<()> {
    let pid_args: Vec<String> = pids.iter().map(u32::to_string).collect();
    let argv: Vec<String> = match (cfg!(target_os = "macos"), app.mac_bundle, cfg!(windows)) {
        (true, Some(bundle), _) => vec![
            "/usr/bin/osascript".into(),
            "-e".into(),
            format!("tell application id \"{bundle}\" to quit"),
        ],
        (_, _, true) => std::iter::once("taskkill".to_owned())
            .chain(pid_args.iter().flat_map(|p| ["/PID".to_owned(), p.clone()]))
            .collect(),
        _ => std::iter::once("kill".to_owned()).chain(pid_args).collect(),
    };
    let opts = crate::spawn::RunOptions {
        timeout: Some(QUIT_WAIT),
        ..Default::default()
    };
    crate::spawn::run(&argv, &opts)
        .map(drop)
        .map_err(|e| Error::Switch(format!("could not ask {} to quit: {e}", app.name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_by_basename_without_exe_ignoring_case() {
        assert!(matches(
            "/Applications/Zed.app/Contents/MacOS/zed",
            &["zed"]
        ));
        assert!(matches(r"C:\Program Files\Zed\Zed.exe", &["zed"]));
        assert!(matches("grok", &["grok"]));
        assert!(!matches("/usr/bin/zedit", &["zed"]));
        assert!(!matches("anything", &[]));
    }

    #[test]
    fn pids_are_found_sorted_and_never_this_process() {
        let me = std::process::id();
        let listing = vec![
            (40, "/usr/local/bin/grok".to_owned()),
            (12, "grok".to_owned()),
            (me, "grok".to_owned()),
            (7, "zsh".to_owned()),
        ];
        assert_eq!(pids_in(&listing, &["grok"]), vec![12, 40]);
    }
}
