//! `haryx ai desktop open`: open Claude Desktop on an account's own data folder, the CLI side of
//! the macOS app's Open/Set Up Desktop button (plan: `docs/desktop-follow-plan.md`). macOS only:
//! Claude Desktop for Windows keeps its sign-in outside the folder (`docs/windows-app-plan.md`).
//! Desktop is only ever asked to quit normally, never force-killed.

use std::path::Path;
use std::time::{Duration, Instant};

use haryx_core::Error;
use haryx_core::desktop::AccountFolder;
use haryx_core::spawn::{self, RunOptions};

use super::CommandError;
use super::accounts::fail;

const BUNDLE_ID: &str = "com.anthropic.claudefordesktop";
const USER_DATA_FLAG: &str = "--user-data-dir=";
/// The main process's executable; helpers run from `Contents/Frameworks/…`.
const MAIN_EXECUTABLE: &str = "Claude.app/Contents/MacOS/Claude";
const QUIT_TIMEOUT: Duration = Duration::from_secs(10);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const PS_TIMEOUT: Duration = Duration::from_secs(5);

/// What Desktop can do for one account, as the macOS app decides it.
#[derive(Debug, PartialEq, Eq)]
enum Target<'a> {
    /// The folder has signed in: open on it.
    Ready(&'a Path),
    /// No folder yet, or one that never signed in: open on it and sign in once.
    SetUp(&'a Path),
}

fn target(row: &AccountFolder) -> Result<Target<'_>, String> {
    let Some(folder) = row.folder.as_deref() else {
        return Err(format!(
            "{} has no account UUID, so Claude Desktop cannot open as it",
            row.email
        ));
    };
    if row.is_mismatch() {
        return Err(format!(
            "{}'s Claude Desktop folder is signed into another account. HaryX leaves that folder alone.",
            row.email
        ));
    }
    Ok(if row.exists && row.signed_in_uuid.is_some() {
        Target::Ready(folder)
    } else {
        Target::SetUp(folder)
    })
}

pub fn open(row: &AccountFolder, relaunch: bool) -> Result<(), CommandError> {
    let error = |msg: String| fail(Error::General(msg));
    let target = target(row).map_err(error)?;
    let (Target::Ready(folder) | Target::SetUp(folder)) = target;
    let folder_text = folder.display().to_string();

    let running = main_processes().map_err(error)?;
    if running.iter().any(|args| runs_on(args, &folder_text)) {
        launch(&[]).map_err(error)?; // already there: bring it to the front
        println!("Claude Desktop is already open as {}", row.email);
        return Ok(());
    }
    if !running.is_empty() {
        if !relaunch {
            return Err(error(format!(
                "Claude Desktop is running on another folder. Quit it, or run again with \
                 --relaunch to quit it and reopen it as {}.",
                row.email
            )));
        }
        quit().map_err(error)?;
    }

    create_owner_only(folder).map_err(|e| {
        error(format!(
            "Could not create the account's Claude Desktop folder: {e}"
        ))
    })?;
    launch(&[format!("{USER_DATA_FLAG}{folder_text}")]).map_err(error)?;
    let on_folder = wait_until(LAUNCH_TIMEOUT, || {
        main_processes().is_ok_and(|all| all.iter().any(|args| runs_on(args, &folder_text)))
    });
    if !on_folder {
        return Err(error(
            "Claude Desktop opened, but not on the account's folder. Quit it and try again.".into(),
        ));
    }
    match target {
        Target::SetUp(_) => println!(
            "Sign in to Claude Desktop as {}. This folder is for that account only.",
            row.email
        ),
        Target::Ready(_) => println!("Claude Desktop is now {}", row.email),
    }
    Ok(())
}

/// The argument lines of every running main Desktop process. An error when they cannot be read:
/// not knowing must never be taken for "not running".
fn main_processes() -> Result<Vec<String>, String> {
    let listing = ps(&["-axo", "pid=,comm="])?;
    main_pids(&listing)
        .into_iter()
        .map(|pid| ps(&["-o", "args=", "-p", &pid]))
        .collect()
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
fn runs_on(args: &str, folder: &str) -> bool {
    let flag = format!("{USER_DATA_FLAG}{folder}");
    args.match_indices(&flag).any(|(i, _)| {
        let after = &args[i + flag.len()..];
        (i == 0 || args[..i].ends_with(' ')) && (after.is_empty() || after.starts_with(' '))
    })
}

/// `open -b`: start Desktop with `args`, or bring a running one to the front.
fn launch(args: &[String]) -> Result<(), String> {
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
fn quit() -> Result<(), String> {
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

fn create_owner_only(folder: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while !condition() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn row(folder: Option<&str>, exists: bool, signed_in: Option<&str>) -> AccountFolder {
        AccountFolder {
            number: 1,
            email: "a@x.com".into(),
            alias: String::new(),
            uuid: "a".into(),
            folder: folder.map(PathBuf::from),
            exists,
            signed_in_uuid: signed_in.map(str::to_owned),
        }
    }

    #[test]
    fn target_follows_the_folder_state() {
        let f = Path::new("/f");
        assert_eq!(
            target(&row(Some("/f"), true, Some("a"))),
            Ok(Target::Ready(f))
        );
        assert_eq!(target(&row(Some("/f"), true, None)), Ok(Target::SetUp(f)));
        assert_eq!(target(&row(Some("/f"), false, None)), Ok(Target::SetUp(f)));
        assert!(target(&row(Some("/f"), true, Some("b"))).is_err());
        assert!(target(&row(None, false, None)).is_err());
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
        let folder = "/Users/me/Library/Application Support/HaryX/desktop/u1";
        let main = "/Applications/Claude.app/Contents/MacOS/Claude";
        assert!(runs_on(&format!("{main} --user-data-dir={folder}"), folder));
        assert!(runs_on(
            &format!("{main} --user-data-dir={folder} --x"),
            folder
        ));
        assert!(!runs_on(
            &format!("{main} --user-data-dir={folder}2"),
            folder
        ));
        assert!(!runs_on(main, folder));
        assert!(!runs_on(&format!("{main} --other={folder}"), folder));
    }
}
