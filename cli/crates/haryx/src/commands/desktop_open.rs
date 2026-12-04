//! `haryx ai desktop open`: open Claude Desktop on an account's own data folder, the CLI side of
//! the apps' Open/Set Up Desktop button (plans: `docs/desktop-follow-plan.md`,
//! `docs/desktop-windows-plan.md`). On macOS one Desktop runs at a time and is only ever asked to
//! quit normally, never force-killed; on Windows each account's Desktop runs next to the others.

use std::path::Path;
use std::time::{Duration, Instant};

use haryx_core::Error;
use haryx_core::desktop::AccountFolder;

use super::CommandError;
use super::accounts::fail;

#[cfg(target_os = "macos")]
#[path = "desktop_open_macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "desktop_open_windows.rs"]
mod platform;
// The Windows command-line parsing and install lookup are tested on every host.
#[cfg(all(test, not(windows)))]
#[allow(dead_code)]
#[path = "desktop_open_windows.rs"]
mod windows_platform;

/// PIDs of the running Desktop processes on each folder, `None` when they cannot be read. On
/// Windows helper processes count too, so a window of any of them can be told apart.
pub fn process_ids(folders: &[Option<&Path>]) -> Option<Vec<Vec<u32>>> {
    let running = platform::processes().ok()?;
    Some(
        folders
            .iter()
            .map(|folder| {
                folder.map_or_else(Vec::new, |f| {
                    running
                        .iter()
                        .filter(|(_, line)| platform::runs_on(line, f))
                        .map(|(pid, _)| *pid)
                        .collect()
                })
            })
            .collect(),
    )
}

/// Where Claude Desktop is installed, found the way `open` finds what it launches; `None` when it
/// is not. `haryx ai doctor` reports this, so it never disagrees with a launch.
pub fn installed_app() -> Option<std::path::PathBuf> {
    platform::installed()
}

const USER_DATA_FLAG: &str = "--user-data-dir=";
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(15);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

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

    let running = platform::main_processes().map_err(error)?;
    if running.iter().any(|args| platform::runs_on(args, folder)) {
        platform::focus(folder).map_err(error)?;
        println!("Claude Desktop is already open as {}", row.email);
        return Ok(());
    }
    if !running.is_empty() && !platform::SIDE_BY_SIDE {
        if !relaunch {
            return Err(error(format!(
                "Claude Desktop is running on another folder. Quit it, or run again with \
                 --relaunch to quit it and reopen it as {}.",
                row.email
            )));
        }
        platform::quit().map_err(error)?;
    }

    create_owner_only(folder).map_err(|e| {
        error(format!(
            "Could not create the account's Claude Desktop folder: {e}"
        ))
    })?;
    platform::launch(folder).map_err(error)?;
    let on_folder = wait_until(LAUNCH_TIMEOUT, || {
        platform::main_processes()
            .is_ok_and(|all| all.iter().any(|args| platform::runs_on(args, folder)))
    });
    if !on_folder {
        return Err(error(
            "Claude Desktop opened, but not on the account's folder. Quit it and try again.".into(),
        ));
    }
    match target {
        Target::SetUp(_) => println!(
            "Sign in to Claude Desktop as {}. This folder is for that account only.{}",
            row.email,
            platform::SIGN_IN_HINT
        ),
        Target::Ready(_) => println!("Claude Desktop is now {}", row.email),
    }
    Ok(())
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
}
