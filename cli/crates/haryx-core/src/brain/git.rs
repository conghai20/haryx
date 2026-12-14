//! The system `git` binary, run on the vault: no libgit2, so LFS filters and credential helpers
//! behave as they do for the user. Never prompts (a scheduled sync has no terminal) and never runs
//! past a time limit.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::spawn::{self, RunOptions, RunOutput, SpawnError};

/// Long enough for a first LFS checkout over a slow link; short enough that a hung remote does not
/// pile scheduled syncs up behind the lock.
pub const TIMEOUT: Duration = Duration::from_secs(600);

/// Program folders a launchd agent's bare PATH leaves out, where git-lfs and gh are usually found.
#[cfg(target_os = "macos")]
const EXTRA_PATH: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin"];
#[cfg(not(target_os = "macos"))]
const EXTRA_PATH: &[&str] = &[];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitError {
    #[error("git is not installed (or not on PATH)")]
    Missing,
    #[error("git {0} timed out")]
    Timeout(String),
    #[error("git {args}: {stderr}")]
    Failed { args: String, stderr: String },
}

impl GitError {
    pub fn stderr(&self) -> &str {
        match self {
            GitError::Failed { stderr, .. } => stderr,
            _ => "",
        }
    }
}

/// `git -C <dir> …`.
#[derive(Debug, Clone)]
pub struct Git {
    pub dir: PathBuf,
    pub timeout: Duration,
}

/// PATH with [`EXTRA_PATH`] appended where missing.
pub fn search_path() -> OsString {
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&current).collect();
    for extra in EXTRA_PATH {
        if !dirs.iter().any(|d| d == Path::new(extra)) {
            dirs.push(PathBuf::from(extra));
        }
    }
    std::env::join_paths(dirs).unwrap_or(current)
}

impl Git {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Git {
            dir: dir.into(),
            timeout: TIMEOUT,
        }
    }

    /// Run and return the output whatever the exit code.
    pub fn run(&self, args: &[&str]) -> Result<RunOutput, GitError> {
        let dir = self.dir.as_os_str().to_owned();
        let argv: Vec<OsString> = ["git".into(), "-C".into(), dir]
            .into_iter()
            .chain(args.iter().map(OsString::from))
            .collect();
        let env = [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GCM_INTERACTIVE", "never"),
            ("GIT_ASKPASS", ""),
            ("SSH_ASKPASS", ""),
        ];
        let mut env: Vec<(OsString, OsString)> =
            env.iter().map(|(k, v)| (k.into(), v.into())).collect();
        env.push(("PATH".into(), search_path()));
        let opts = RunOptions {
            env,
            timeout: Some(self.timeout),
            ..RunOptions::default()
        };
        match spawn::run(&argv, &opts) {
            Ok(out) => Ok(out),
            Err(SpawnError::Timeout { .. }) => Err(GitError::Timeout(args.join(" "))),
            Err(SpawnError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(GitError::Missing)
            }
            Err(SpawnError::Io(e)) => Err(GitError::Failed {
                args: args.join(" "),
                stderr: e.to_string(),
            }),
        }
    }

    /// Run; a non-zero exit is an error carrying stderr. Returns stdout with the end trimmed.
    pub fn ok(&self, args: &[&str]) -> Result<String, GitError> {
        let out = self.run(args)?;
        if out.success() {
            return Ok(out.stdout.trim_end().to_owned());
        }
        let stderr = if out.stderr.trim().is_empty() {
            out.stdout.trim().to_owned()
        } else {
            out.stderr.trim().to_owned()
        };
        Err(GitError::Failed {
            args: args.join(" "),
            stderr,
        })
    }

    /// `git config --get`, `None` when unset.
    pub fn config(&self, key: &str) -> Option<String> {
        self.ok(&["config", "--get", key])
            .ok()
            .filter(|v| !v.is_empty())
    }

    pub fn git_dir(&self) -> PathBuf {
        self.dir.join(".git")
    }

    /// A merge is waiting to be concluded.
    pub fn merging(&self) -> bool {
        self.git_dir().join("MERGE_HEAD").is_file()
    }

    /// Paths git still lists as unmerged.
    pub fn unmerged(&self) -> Result<Vec<String>, GitError> {
        let out = self.ok(&["diff", "--name-only", "--diff-filter=U", "-z"])?;
        Ok(split_z(&out))
    }
}

/// NUL-separated output (`-z`) as paths.
pub fn split_z(text: &str) -> Vec<String> {
    text.split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// git is installed: `git --version` runs.
pub fn installed() -> bool {
    Git::at(".").run(&["--version"]).is_ok_and(|o| o.success())
}

/// git-lfs is installed: `git lfs version` runs.
pub fn lfs_installed() -> bool {
    Git::at(".")
        .run(&["lfs", "version"])
        .is_ok_and(|o| o.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_z_drops_the_trailing_empty_entry() {
        assert_eq!(split_z("a b.md\0c.md\0"), vec!["a b.md", "c.md"]);
        assert!(split_z("").is_empty());
    }

    #[test]
    fn failed_command_carries_stderr() {
        let dir = tempfile::tempdir().unwrap();
        let err = Git::at(dir.path()).ok(&["log"]).unwrap_err();
        assert!(matches!(err, GitError::Failed { .. }), "{err:?}");
        assert!(err.stderr().contains("not a git repository"), "{err}");
    }
}
