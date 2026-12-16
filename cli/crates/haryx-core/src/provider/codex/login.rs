//! Adding accounts, and running the unmodified `codex`.
//!
//! `codex login` (browser or device code) and `codex logout` revoke the refresh token already in the
//! home they run in. So HaryX signs in only into an **empty** staging `CODEX_HOME`, forced to the file
//! store, reads the `auth.json` it leaves, seals it into a slot and deletes the staging home. It never
//! runs `login` or `logout` against a home that holds a saved account.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::auth::AuthJson;
use super::store::{Account, CodexStore, Saved};
use crate::{Error, Result};

/// Forces the staging login to write `auth.json`, whatever the user's config says.
const FILE_STORE_OVERRIDE: &str = "cli_auth_credentials_store=\"file\"";
const VERSION_TIMEOUT: Duration = Duration::from_secs(20);

/// How to sign in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginMode {
    Browser,
    DeviceCode,
}

/// The `codex` on PATH, else where its installers put it.
pub fn codex_bin() -> Result<PathBuf> {
    let home = crate::paths::home_dir().ok();
    find_codex(std::env::var_os("PATH").as_deref(), home.as_deref()).ok_or_else(|| {
        Error::Session(format!(
            "Codex CLI is not installed (no `codex` on PATH). Install it: {}",
            super::INSTALL_HINT
        ))
    })
}

/// The wake agent that restarts Codex's background server runs under launchd, whose bare PATH
/// (`/usr/bin:/bin:…`) has neither Homebrew's folder nor `~/.local/bin`.
fn find_codex(path_var: Option<&std::ffi::OsStr>, home: Option<&Path>) -> Option<PathBuf> {
    let name = std::ffi::OsStr::new("codex");
    let mut dirs: Vec<PathBuf> = home
        .map(|h| {
            vec![
                h.join(".local").join("bin"),
                h.join(".npm-global").join("bin"),
            ]
        })
        .unwrap_or_default();
    if !cfg!(windows) {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    crate::spawn::resolve(name, path_var).or_else(|| {
        dirs.iter()
            .find_map(|d| crate::spawn::resolve(name, Some(d.as_os_str())))
    })
}

/// `codex --version` (`codex-cli 0.98.0`), when it answers; remembered per executable.
pub fn codex_version(bin: &Path) -> Option<String> {
    crate::tool_version::cached(bin, |bin| {
        let opts = crate::spawn::RunOptions {
            env: vec![("NO_COLOR".into(), "1".into())],
            timeout: Some(VERSION_TIMEOUT),
            ..Default::default()
        };
        let out = crate::spawn::run(&[bin.as_os_str(), "--version".as_ref()], &opts).ok()?;
        crate::provider::gemini::home::parse_version(&out.stdout)
    })
}

/// An empty, private staging `CODEX_HOME` with a random name in the store, deleted when dropped.
/// Only a folder this process created is ever deleted.
struct Staging(Option<tempfile::TempDir>);

impl Staging {
    fn new(store: &CodexStore) -> Result<Staging> {
        std::fs::create_dir_all(store.root())?;
        // A name no other process holds, created owner-only on Unix.
        let mut builder = tempfile::Builder::new();
        builder.prefix("staging-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir_in(store.root())?;
        Ok(Staging(Some(dir)))
    }

    fn path(&self) -> &Path {
        self.0.as_ref().expect("held until dropped").path()
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Some(dir) = self.0.take() {
            let path = dir.path().to_path_buf();
            if let Err(e) = dir.close() {
                log::warn!("could not delete {}: {e}", path.display());
            }
        }
    }
}

/// Sign in with `codex login` in a staging home and seal the result into a slot (`into` for "sign in
/// again"). `codex` talks to the user directly on this terminal.
pub fn add_chatgpt(
    store: &CodexStore,
    mode: LoginMode,
    alias: Option<&str>,
    into: Option<i64>,
    now: i64,
) -> Result<(Account, Saved)> {
    let bin = store.codex_bin()?;
    let staging = Staging::new(store)?;
    let mut args: Vec<OsString> = vec!["login".into(), "-c".into(), FILE_STORE_OVERRIDE.into()];
    if mode == LoginMode::DeviceCode {
        args.push("--device-auth".into());
    }
    let status = std::process::Command::new(&bin)
        .args(&args)
        .env("CODEX_HOME", staging.path())
        .status()
        .map_err(|e| Error::Session(format!("Could not start Codex CLI: {e}")))?;
    if !status.success() {
        return Err(Error::Session(format!(
            "codex login did not finish ({status}); nothing was saved"
        )));
    }
    let text =
        std::fs::read_to_string(staging.path().join(super::live::AUTH_FILE)).map_err(|_| {
            Error::Session(
                "codex login finished without writing a sign-in; nothing was saved".into(),
            )
        })?;
    let auth = AuthJson::parse(&text)?;
    if auth.kind() != super::Kind::ChatGpt {
        return Err(Error::Validation(
            "codex login did not leave a ChatGPT sign-in; use add-key for API keys".into(),
        ));
    }
    store.save(&auth, alias, into, now)
}

/// Seal an OpenAI API key into a slot. Codex needs nothing more: an API key has nothing to refresh.
pub fn add_api_key(
    store: &CodexStore,
    key: &str,
    alias: Option<&str>,
    now: i64,
) -> Result<(Account, Saved)> {
    let auth = AuthJson::api_key(key)?;
    store.save(&auth, alias, None, now)
}

/// Replace this process with `codex <args>` (or run it and exit with its status on Windows).
pub fn exec_codex(store: &CodexStore, args: &[String]) -> Result<()> {
    let bin = store.codex_bin()?;
    // The background server keeps the account it started with; a session of its own starts on the
    // live one, whatever was switched since.
    let args: Vec<String> = super::helper::supports_no_daemon(&bin)
        .then(|| "--no-daemon".to_owned())
        .into_iter()
        .chain(args.iter().cloned())
        .collect();
    crate::session_manager::exec(&bin, &args, &[], &[])
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::provider::codex::auth::tests::chatgpt_auth;
    use crate::provider::codex::store::tests::store;
    use crate::test_exec::write_exec;

    #[test]
    fn a_bare_launchd_path_still_finds_codex_in_the_users_bin() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join(".local").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let bare = std::ffi::OsStr::new("/nonexistent");
        write_exec(&bin.join("codex"), "#!/bin/sh\n");
        assert_eq!(
            find_codex(Some(bare), Some(home.path())),
            Some(bin.join("codex"))
        );
        // PATH still comes first.
        let on_path = tempfile::tempdir().unwrap();
        write_exec(&on_path.path().join("codex"), "#!/bin/sh\n");
        assert_eq!(
            find_codex(Some(on_path.path().as_os_str()), Some(home.path())),
            Some(on_path.path().join("codex"))
        );
    }

    /// A fake `codex login` that records its arguments and `CODEX_HOME`, and writes `auth.json`
    /// there only when the home is empty (as a real one must be).
    fn fake_codex(dir: &Path, auth: &str) -> PathBuf {
        let bin = dir.join("codex");
        std::fs::write(dir.join("auth.src"), auth).unwrap();
        let body = format!(
            "#!/bin/sh\necho \"$@\" > {log}\necho \"$CODEX_HOME\" >> {log}\n\
             if [ -n \"$(ls -A \"$CODEX_HOME\")\" ]; then exit 3; fi\n\
             cp {src} \"$CODEX_HOME/auth.json\"\n",
            log = dir.join("args.log").display(),
            src = dir.join("auth.src").display(),
        );
        write_exec(&bin, &body);
        bin
    }

    #[test]
    fn add_signs_in_to_an_empty_staging_home_and_deletes_it() {
        let (sb, store) = store();
        let dir = sb.dir("bin");
        let bin = fake_codex(&dir, &chatgpt_auth("a@x.com", "acct-a", "user-a", "1"));
        let store = store.with_codex_bin(bin);
        let (account, saved) =
            add_chatgpt(&store, LoginMode::DeviceCode, Some("home"), None, 5).unwrap();
        assert_eq!(saved, Saved::Added);
        assert_eq!(account.email.as_deref(), Some("a@x.com"));
        let log = std::fs::read_to_string(dir.join("args.log")).unwrap();
        assert!(log.contains("login -c cli_auth_credentials_store=\"file\" --device-auth"));
        let staging = log.lines().nth(1).unwrap();
        assert!(!Path::new(staging).exists(), "staging home was deleted");
        assert!(
            !store.codex_home().join("auth.json").exists(),
            "live untouched"
        );
        assert_eq!(
            store.sealed(&account).unwrap().refresh_token(),
            Some("rt-1")
        );
    }

    #[test]
    fn staging_never_touches_a_folder_it_did_not_create() {
        let (_sb, store) = store();
        let other = store.root().join(format!("staging-{}", std::process::id()));
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("keep"), "x").unwrap();
        let path = {
            let staging = Staging::new(&store).unwrap();
            assert_ne!(staging.path(), other);
            assert!(staging.path().starts_with(store.root()));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(staging.path())
                    .unwrap()
                    .permissions()
                    .mode();
                assert_eq!(mode & 0o777, 0o700);
            }
            staging.path().to_path_buf()
        };
        assert!(!path.exists(), "its own folder is deleted");
        assert!(other.join("keep").exists(), "another folder is left alone");
    }

    #[test]
    fn a_failed_login_saves_nothing() {
        let (sb, store) = store();
        let bin = sb.dir("bin").join("codex");
        write_exec(&bin, "#!/bin/sh\nexit 1\n");
        let store = store.with_codex_bin(bin);
        let err = add_chatgpt(&store, LoginMode::Browser, None, None, 5).unwrap_err();
        assert!(err.to_string().contains("did not finish"));
        assert!(store.list().unwrap().0.is_empty());
    }

    #[test]
    fn api_keys_are_added_without_codex() {
        let (_sb, store) = store();
        let (a, _) = add_api_key(&store, "sk-proj-abcdefghijklmnop1234", Some("ci"), 1).unwrap();
        assert_eq!(a.key_hint.as_deref(), Some("1234"));
        let (again, saved) = add_api_key(&store, "sk-proj-abcdefghijklmnop1234", None, 2).unwrap();
        assert_eq!((again.num, saved), (a.num, Saved::Updated));
        assert!(add_api_key(&store, "short", None, 3).is_err());
    }
}
