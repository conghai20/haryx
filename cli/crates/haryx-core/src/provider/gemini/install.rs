//! Installing (or updating) Gemini CLI: `npm install -g` when Node.js is here, else Homebrew on
//! macOS. Both put `gemini` in a folder that is already on PATH for whoever runs them (npm's global
//! bin, Homebrew's bin), so nothing has to be added to PATH by hand.

use std::ffi::OsStr;
use std::path::PathBuf;

use crate::{Error, Result};

/// npm's package; `@latest` also updates an old copy.
const NPM_ARGS: &[&str] = &["install", "-g", "@google/gemini-cli@latest"];
/// Homebrew's formula; `brew install` also upgrades an outdated one.
const BREW_ARGS: &[&str] = &["install", "gemini-cli"];

/// The installer to run: a program found on `path_var` and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    pub program: PathBuf,
    pub args: &'static [&'static str],
}

impl Installer {
    /// How a person would type it.
    pub fn command_line(&self) -> String {
        let name = self
            .program
            .file_stem()
            .map_or_else(|| "npm".into(), |s| s.to_string_lossy().into_owned());
        std::iter::once(name.as_str())
            .chain(self.args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// npm when it is on `path_var`; else Homebrew on macOS (`macos` is a parameter so tests cover both).
pub fn installer(path_var: Option<&OsStr>, macos: bool) -> Option<Installer> {
    let find = |name: &str| crate::spawn::resolve(OsStr::new(name), path_var);
    find("npm")
        .map(|program| Installer {
            program,
            args: NPM_ARGS,
        })
        .or_else(|| {
            macos
                .then(|| find("brew"))
                .flatten()
                .map(|program| Installer {
                    program,
                    args: BREW_ARGS,
                })
        })
}

/// The installer for this process's PATH.
pub fn current() -> Option<Installer> {
    installer(
        std::env::var_os("PATH").as_deref(),
        cfg!(target_os = "macos"),
    )
}

/// What to tell someone with neither npm nor Homebrew.
pub fn needs_node() -> String {
    let brew = if cfg!(target_os = "macos") {
        " (or Homebrew from https://brew.sh)"
    } else {
        ""
    };
    format!(
        "Gemini CLI needs Node.js 20 or newer, and npm was not found. Install Node.js from \
         https://nodejs.org{brew}, then open a new terminal and run `{} --provider gemini install` \
         again.",
        crate::AI_PROG
    )
}

/// Run the installer in this terminal, its output shown as it goes.
pub fn run(installer: &Installer) -> Result<()> {
    let status = std::process::Command::new(&installer.program)
        .args(installer.args)
        .status()
        .map_err(|e| {
            Error::General(format!(
                "Could not start `{}`: {e}",
                installer.command_line()
            ))
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::General(format!(
            "`{}` failed ({status}); its output above says why.",
            installer.command_line()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(dir: &std::path::Path, name: &str) {
        let path = dir.join(if cfg!(windows) {
            format!("{name}.cmd")
        } else {
            name.to_owned()
        });
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn prefers_npm_then_homebrew_on_macos_only() {
        let npm = tempfile::tempdir().unwrap();
        let brew = tempfile::tempdir().unwrap();
        tool(npm.path(), "npm");
        tool(brew.path(), "brew");
        let both = std::env::join_paths([brew.path(), npm.path()]).unwrap();
        let only_brew = brew.path().as_os_str();

        let chosen = installer(Some(&both), true).unwrap();
        assert_eq!(chosen.args, NPM_ARGS);
        assert_eq!(
            chosen.command_line(),
            "npm install -g @google/gemini-cli@latest"
        );
        let chosen = installer(Some(only_brew), true).unwrap();
        assert_eq!(chosen.command_line(), "brew install gemini-cli");
        assert_eq!(installer(Some(only_brew), false), None);
        assert_eq!(installer(Some(OsStr::new("")), true), None);
    }

    #[test]
    fn needs_node_names_the_retry_command() {
        assert!(needs_node().contains("--provider gemini install"));
    }
}
