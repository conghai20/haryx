//! macOS side of `haryx ai desktop open`: one Claude.app runs at a time, so another account's
//! Desktop is asked to quit (as ⌘Q does, never force-killed) before it reopens on this folder.

use std::path::{Path, PathBuf};
use std::time::Duration;

use haryx_core::spawn::{self, RunOptions};

use super::{USER_DATA_FLAG, wait_until};

/// One Desktop at a time: a Desktop on another folder must quit before this one opens.
pub const SIDE_BY_SIDE: bool = false;
pub const SIGN_IN_HINT: &str = "";

const BUNDLE_ID: &str = "com.anthropic.claudefordesktop";
/// The main process's executable; helpers run from `Contents/Frameworks/…`.
const MAIN_EXECUTABLE: &str = "Claude.app/Contents/MacOS/Claude";
const QUIT_TIMEOUT: Duration = Duration::from_secs(10);
const PS_TIMEOUT: Duration = Duration::from_secs(5);

/// Where Claude.app is installed: the system Applications folder, then the user's. `open -b` would
/// also find a copy elsewhere, but these are where Anthropic's download goes.
pub fn installed() -> Option<PathBuf> {
    let home = haryx_core::paths::home_dir().ok()?;
    pick_app(&home, Path::is_dir)
}

fn pick_app(home: &Path, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    [
        PathBuf::from("/Applications/Claude.app"),
        home.join("Applications").join("Claude.app"),
    ]
    .into_iter()
    .find(|p| exists(p))
}

/// Every running main Desktop process: its PID and argument line. An error when they cannot be
/// read: not knowing must never be taken for "not running".
pub fn processes() -> Result<Vec<(u32, String)>, String> {
    let listing = ps(&["-axo", "pid=,comm="])?;
    main_pids(&listing)
        .into_iter()
        .filter_map(|pid| Some((pid.parse().ok()?, pid)))
        .map(|(id, pid)| Ok((id, ps(&["-o", "args=", "-p", &pid])?)))
        .collect()
}

/// The argument lines of every running main Desktop process.
pub fn main_processes() -> Result<Vec<String>, String> {
    Ok(processes()?.into_iter().map(|(_, args)| args).collect())
}

fn ps(args: &[&str]) -> Result<String, String> {
    let opts = RunOptions {
        env: vec![("LC_ALL".into(), "C".into())],
        timeout: Some(PS_TIMEOUT),
        ..Default::default()
    };
    let argv: Vec<&str> = std::iter::once("ps").chain(args.iter().copied()).collect();
    match spawn::run(&argv, &opts) {
        Ok(out) if out.success() => Ok(out.stdout.trim().to_owned()),
        Ok(out) => Err(format!(
            "Cannot tell whether Claude Desktop is running: {}",
            out.stderr.trim()
        )),
        Err(e) => Err(format!(
            "Cannot tell whether Claude Desktop is running: {e}"
        )),
    }
}

/// PIDs from `ps -axo pid=,comm=` whose executable is Desktop's main one.
fn main_pids(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| line.trim().split_once(' '))
        .filter(|(_, comm)| comm.trim().ends_with(MAIN_EXECUTABLE))
        .map(|(pid, _)| pid.to_owned())
        .collect()
}

/// Whether a process's argument line carries `--user-data-dir=<folder>` as a whole argument.
pub fn runs_on(args: &str, folder: &Path) -> bool {
    let flag = format!("{USER_DATA_FLAG}{}", folder.display());
    args.match_indices(&flag).any(|(i, _)| {
        let after = &args[i + flag.len()..];
        (i == 0 || args[..i].ends_with(' ')) && (after.is_empty() || after.starts_with(' '))
    })
}

/// Start Desktop on `folder`.
pub fn launch(folder: &Path) -> Result<(), String> {
    open_b(&[format!("{USER_DATA_FLAG}{}", folder.display())])
}

/// Bring the running Desktop (already on `folder`) to the front.
pub fn focus(_folder: &Path) -> Result<(), String> {
    open_b(&[])
}

/// `open -b`: start Desktop with `args`, or bring a running one to the front.
fn open_b(args: &[String]) -> Result<(), String> {
    let mut argv = vec!["/usr/bin/open", "-b", BUNDLE_ID];
    if !args.is_empty() {
        argv.push("--args");
        argv.extend(args.iter().map(String::as_str));
    }
    match spawn::run(&argv, &RunOptions::default()) {
        Ok(out) if out.success() => Ok(()),
        Ok(out) => Err(format!(
            "Claude Desktop could not be opened (is it installed?): {}",
            out.stderr.trim()
        )),
        Err(e) => Err(format!("Claude Desktop could not be opened: {e}")),
    }
}

/// Ask Desktop to quit, as ⌘Q does, and wait for it to be gone.
pub fn quit() -> Result<(), String> {
    let script = format!("tell application id \"{BUNDLE_ID}\" to quit");
    spawn::run(
        &["/usr/bin/osascript", "-e", &script],
        &RunOptions::default(),
    )
    .map_err(|e| format!("Could not ask Claude Desktop to quit: {e}"))?;
    let gone = wait_until(QUIT_TIMEOUT, || {
        main_processes().is_ok_and(|all| all.is_empty())
    });
    if gone {
        Ok(())
    } else {
        Err(
            "Claude Desktop did not quit within 10 seconds, so it was not reopened. Quit it \
             yourself, then try again."
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_claude_app_in_either_applications_folder() {
        let home = Path::new("/Users/a");
        let mine = home.join("Applications/Claude.app");
        assert_eq!(
            pick_app(home, |_| true),
            Some(PathBuf::from("/Applications/Claude.app"))
        );
        assert_eq!(pick_app(home, |p| p == mine), Some(mine.clone()));
        assert_eq!(pick_app(home, |_| false), None);
    }

    #[test]
    fn main_pids_skip_helpers_and_other_apps() {
        let listing = "  101 /Applications/Claude.app/Contents/MacOS/Claude
  102 /Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper
  103 /Users/me/.local/bin/claude
  104 /Applications/Claude.app/Contents/MacOS/Claude";
        assert_eq!(main_pids(listing), ["101", "104"]);
    }

    #[test]
    fn runs_on_needs_the_whole_folder_argument() {
        let folder = Path::new("/Users/me/Library/Application Support/HaryX/desktop/u1");
        let f = folder.display();
        let main = "/Applications/Claude.app/Contents/MacOS/Claude";
        assert!(runs_on(&format!("{main} --user-data-dir={f}"), folder));
        assert!(runs_on(&format!("{main} --user-data-dir={f} --x"), folder));
        assert!(!runs_on(&format!("{main} --user-data-dir={f}2"), folder));
        assert!(!runs_on(main, folder));
        assert!(!runs_on(&format!("{main} --other={f}"), folder));
    }
}
