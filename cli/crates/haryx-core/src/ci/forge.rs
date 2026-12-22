//! Where a target's secret lives: a GitHub Actions secret or a GitLab CI/CD variable. Each forge
//! has its own names and its own CLI (`gh`, `glab`); HaryX drives the CLI with the token on stdin
//! and never holds a GitHub or GitLab credential.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::store::Target;
use crate::error::{Error, Result};
use crate::spawn::{self, RunOptions, SpawnError};

const CLI_TIMEOUT: Duration = Duration::from_secs(60);
/// GitHub's limits: owner 39 characters, repository 100, secret name 255, environment 255.
/// GitLab's: a path segment 255, a variable key 255, an environment scope 255.
const MAX_PART: usize = 100;
const MAX_NAME: usize = 255;
/// GitLab nests groups up to 20 levels; with the project that is 21 path segments.
const MAX_GITLAB_SEGMENTS: usize = 21;
/// The longest piece of a CLI's error text kept in `ci.json` and shown.
const MAX_ERROR_CHARS: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    /// A GitHub Actions secret, written with `gh secret set`.
    #[default]
    Github,
    /// A GitLab CI/CD variable (masked), written with `glab variable update|set`.
    Gitlab,
}

impl Forge {
    pub fn is_github(&self) -> bool {
        *self == Forge::Github
    }

    /// The name shown to people.
    pub fn label(self) -> &'static str {
        match self {
            Forge::Github => "GitHub",
            Forge::Gitlab => "GitLab",
        }
    }

    /// The forge a pasted URL names: GitLab for a gitlab.com URL, else `fallback`.
    pub fn from_input(input: &str, fallback: Forge) -> Forge {
        let text = input.trim();
        let gitlab = GITLAB_PREFIXES.iter().any(|p| text.starts_with(p));
        if gitlab { Forge::Gitlab } else { fallback }
    }

    fn prefixes(self) -> &'static [&'static str] {
        match self {
            Forge::Github => &GITHUB_PREFIXES,
            Forge::Gitlab => &GITLAB_PREFIXES,
        }
    }

    /// The repository path from what a user may paste: `owner/name` (GitLab: `group/sub/project`),
    /// or its web or SSH URL, with or without `.git` or a trailing slash.
    pub fn normalize_repo(self, input: &str) -> Result<String> {
        let text = input.trim();
        let text = self
            .prefixes()
            .iter()
            .find_map(|prefix| text.strip_prefix(prefix))
            .unwrap_or(text);
        let text = text.trim_end_matches('/');
        let text = text.strip_suffix(".git").unwrap_or(text);
        let invalid = || {
            Error::Validation(match self {
                Forge::Github => {
                    format!("'{input}' is not a GitHub repository: use owner/name, e.g. acme/api")
                }
                Forge::Gitlab => format!(
                    "'{input}' is not a GitLab project: use group/project, e.g. acme/api or \
                     acme/backend/api"
                ),
            })
        };
        let parts: Vec<&str> = text.split('/').collect();
        let count_ok = match self {
            Forge::Github => parts.len() == 2,
            Forge::Gitlab => (2..=MAX_GITLAB_SEGMENTS).contains(&parts.len()),
        };
        let part_ok = |part: &&str| {
            !part.is_empty()
                && part.len() <= MAX_PART
                && !part.starts_with(['-', '.'])
                && part.chars().all(is_repo_char)
        };
        if !count_ok || !parts.iter().all(part_ok) {
            return Err(invalid());
        }
        Ok(parts.join("/"))
    }

    /// A secret name the forge accepts. GitHub stores names upper-cased and refuses a leading
    /// digit or `GITHUB_`; GitLab keys are case-sensitive, so they are kept as typed.
    pub fn normalize_secret_name(self, input: &str) -> Result<String> {
        let trimmed = input.trim();
        let name = match self {
            Forge::Github => trimmed.to_ascii_uppercase(),
            Forge::Gitlab => trimmed.to_owned(),
        };
        let chars_ok = !name.is_empty()
            && name.len() <= MAX_NAME
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let valid = match self {
            Forge::Github => {
                chars_ok
                    && !name.starts_with(|c: char| c.is_ascii_digit())
                    && !name.starts_with("GITHUB_")
            }
            Forge::Gitlab => chars_ok,
        };
        if valid {
            return Ok(name);
        }
        Err(Error::Validation(match self {
            Forge::Github => format!(
                "'{input}' is not a secret name GitHub accepts: letters, digits and _, not \
                 starting with a digit or GITHUB_"
            ),
            Forge::Gitlab => {
                format!("'{input}' is not a variable key GitLab accepts: letters, digits and _")
            }
        }))
    }

    /// A GitHub deployment environment, or a GitLab environment scope (which may also hold `/`
    /// and a `*` wildcard, e.g. `review/*`).
    pub fn normalize_environment(self, input: &str) -> Result<String> {
        let name = input.trim();
        let extra_ok = |c: char| match self {
            Forge::Github => matches!(c, '-' | '_' | '.' | ' '),
            Forge::Gitlab => matches!(c, '-' | '_' | '.' | ' ' | '/' | '*'),
        };
        let valid = !name.is_empty()
            && name.len() <= MAX_NAME
            && !name.starts_with('-')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || extra_ok(c));
        if valid {
            return Ok(name.to_owned());
        }
        Err(Error::Validation(match self {
            Forge::Github => {
                format!("'{input}' is not an environment name: letters, digits, space, - _ and .")
            }
            Forge::Gitlab => format!(
                "'{input}' is not an environment scope: letters, digits, space, - _ . / and *"
            ),
        }))
    }
}

const GITHUB_PREFIXES: [&str; 4] = [
    "https://github.com/",
    "http://github.com/",
    "github.com/",
    "git@github.com:",
];
const GITLAB_PREFIXES: [&str; 4] = [
    "https://gitlab.com/",
    "http://gitlab.com/",
    "gitlab.com/",
    "git@gitlab.com:",
];

fn is_repo_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// Write `token` to `target`'s secret, on whichever forge it lives.
pub fn push(target: &Target, token: &str) -> std::result::Result<(), String> {
    match target.forge {
        Forge::Github => gh_push(target, token),
        Forge::Gitlab => glab_push(target, token),
    }
}

/// Delete `target`'s secret on its forge. Already gone counts as done.
pub fn delete(target: &Target) -> std::result::Result<(), String> {
    let result = match target.forge {
        Forge::Github => run(Forge::Github, &gh_args(target, "delete"), None),
        Forge::Gitlab => run(Forge::Gitlab, &glab_args(target, "delete", false), None),
    };
    match result {
        Err(why) if !is_not_found(&why) => Err(why),
        _ => Ok(()),
    }
}

fn is_not_found(why: &str) -> bool {
    why.contains("404") || why.to_lowercase().contains("not found")
}

/// `gh secret set`, the token on stdin (never in argv, where other users could read it).
fn gh_push(target: &Target, token: &str) -> std::result::Result<(), String> {
    run(Forge::Github, &gh_args(target, "set"), Some(token))
}

fn gh_args<'a>(target: &'a Target, verb: &'a str) -> Vec<&'a str> {
    let mut args = vec!["secret", verb, "--repo", target.repo.as_str()];
    if let Some(env) = &target.environment {
        args.extend(["--env", env.as_str()]);
    }
    args.extend(["--", target.secret.as_str()]);
    args
}

/// `glab variable update`, falling back to `set` when the variable does not exist yet (`set` only
/// creates). The token goes on stdin; the variable is masked so job logs hide it, and raw so `$`
/// in it is never expanded.
fn glab_push(target: &Target, token: &str) -> std::result::Result<(), String> {
    match run(
        Forge::Gitlab,
        &glab_args(target, "update", true),
        Some(token),
    ) {
        Err(why) if is_not_found(&why) => {
            run(Forge::Gitlab, &glab_args(target, "set", true), Some(token))
        }
        other => other,
    }
}

fn glab_args<'a>(target: &'a Target, verb: &'a str, write: bool) -> Vec<&'a str> {
    let mut args = vec!["variable", verb, "--repo", target.repo.as_str()];
    if let Some(scope) = &target.environment {
        args.extend(["--scope", scope.as_str()]);
    }
    if write {
        args.extend(["--masked", "--raw"]);
    }
    args.extend(["--", target.secret.as_str()]);
    args
}

fn options(input: Option<&str>) -> RunOptions {
    RunOptions {
        env: vec![
            ("PATH".into(), crate::brain::git::search_path()),
            // Fail rather than wait on a prompt no one sees.
            ("GH_PROMPT_DISABLED".into(), "1".into()),
            ("NO_PROMPT".into(), "1".into()),
            // Keep glab's update notice out of the error text.
            ("GLAB_CHECK_UPDATE".into(), "false".into()),
        ],
        input: input.map(|s| s.as_bytes().to_vec()),
        timeout: Some(CLI_TIMEOUT),
        ..RunOptions::default()
    }
}

/// A CLI's last error line made safe to store and print: no control characters, never the token,
/// at most [`MAX_ERROR_CHARS`].
pub(super) fn clean_error(line: &str, secret: Option<&str>) -> String {
    let masked = match secret {
        Some(s) if !s.is_empty() => line.replace(s, "***"),
        _ => line.to_owned(),
    };
    masked
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_ERROR_CHARS)
        .collect()
}

fn run(forge: Forge, args: &[&str], input: Option<&str>) -> std::result::Result<(), String> {
    let (bin, install) = match forge {
        Forge::Github => ("gh", "https://cli.github.com"),
        Forge::Gitlab => ("glab", "https://gitlab.com/gitlab-org/cli"),
    };
    let argv: Vec<&str> = std::iter::once(bin).chain(args.iter().copied()).collect();
    match spawn::run(&argv, &options(input)) {
        Ok(out) if out.success() => Ok(()),
        Ok(out) => {
            let detail = out.stderr.trim();
            let signed_out = detail.contains(&format!("{bin} auth login"))
                || detail.contains("not logged")
                || detail.contains("401 Unauthorized");
            Err(if signed_out {
                format!(
                    "the {} CLI is not signed in: run '{bin} auth login'",
                    forge.label()
                )
            } else if detail.is_empty() {
                format!("{bin} exited with {}", out.code.unwrap_or(-1))
            } else {
                clean_error(detail.lines().last().unwrap_or(detail), input)
            })
        }
        Err(SpawnError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "the {} CLI ({bin}) is not installed: get it from {install}",
            forge.label()
        )),
        Err(e) => Err(format!("{bin}: {e}")),
    }
}
