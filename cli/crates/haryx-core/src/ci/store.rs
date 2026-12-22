//! `ci.json`: the CI secret targets and what was last pushed to each.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::forge::Forge;
use super::{API_KEY_SECRET, OAUTH_SECRET};
use crate::error::{Error, Result};
use crate::fsutil::{WriteOptions, atomic_write_text};
use crate::locking::FileLock;

pub const STATE_FILE: &str = "ci.json";
pub const LOCK_FILE: &str = "ci.lock";
const SCHEMA_VERSION: i64 = 1;
const LOCK_TIMEOUT: Duration = Duration::from_secs(90);

/// What was last pushed to a target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pushed {
    /// The account's email (its stable identity: slot numbers move).
    pub email: String,
    /// [`super::fingerprint`] of the token pushed, so a re-added token is pushed again.
    pub fingerprint: String,
    /// When, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
}

/// One GitHub Actions secret or GitLab CI/CD variable HaryX keeps filled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    /// Where the secret lives; GitHub when absent, as in files written before GitLab support.
    #[serde(default, skip_serializing_if = "Forge::is_github")]
    pub forge: Forge,
    /// `owner/name` (GitLab: `group/sub/project`).
    pub repo: String,
    /// A deployment environment's secret (GitLab: an environment scope) instead of one for the
    /// whole repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The secret's name, upper case.
    pub secret: String,
    /// The pinned account's email; `None` follows the setup-token account with most quota left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// With no pinned account: choose only among this group's accounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub added: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed: Option<Pushed>,
    /// Why the last push failed; cleared by the next good one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl Target {
    /// `owner/name:SECRET`, or `owner/name@environment:SECRET`, with `gitlab:` in front for a
    /// GitLab variable: unique per store.
    pub fn id(&self) -> String {
        let forge = match self.forge {
            Forge::Github => "",
            Forge::Gitlab => "gitlab:",
        };
        match &self.environment {
            Some(env) => format!("{forge}{}@{env}:{}", self.repo, self.secret),
            None => format!("{forge}{}:{}", self.repo, self.secret),
        }
    }

    /// Whether `id` names this target (repository and environment compare case-insensitively, as
    /// GitHub does).
    pub fn matches(&self, id: &str) -> bool {
        self.id().eq_ignore_ascii_case(id.trim())
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Doc {
    #[serde(default)]
    schema_version: i64,
    #[serde(default)]
    targets: Vec<Target>,
}

/// Reads and writes `ci.json` in the HaryX store.
pub struct CiStore {
    dir: PathBuf,
}

impl CiStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        CiStore { dir: dir.into() }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(STATE_FILE)
    }

    fn lock_path(&self) -> PathBuf {
        self.dir.join(LOCK_FILE)
    }

    /// The targets on disk; none when the file does not exist yet.
    pub fn load(&self) -> Result<Vec<Target>> {
        read(&self.path())
    }

    /// Change the targets under the CI lock, so a running sync finishes first and no update is lost
    /// to a concurrent one. `change` returns the new list and a value handed back to the caller.
    pub fn update<T>(
        &self,
        change: impl FnOnce(Vec<Target>) -> Result<(Vec<Target>, T)>,
    ) -> Result<T> {
        let _lock = FileLock::lock(self.lock_path(), LOCK_TIMEOUT)?;
        let before = self.load()?;
        let (after, value) = change(before.clone())?;
        if after != before {
            self.write(&after)?;
        }
        Ok(value)
    }

    fn write(&self, targets: &[Target]) -> Result<()> {
        std::fs::create_dir_all(&self.dir)
            .map_err(|e| Error::General(format!("cannot create {}: {e}", self.dir.display())))?;
        let doc = Doc {
            schema_version: SCHEMA_VERSION,
            targets: targets.to_vec(),
        };
        let text = serde_json::to_string_pretty(&doc)
            .map_err(|e| Error::General(format!("cannot encode {STATE_FILE}: {e}")))?;
        atomic_write_text(&self.path(), &text, WriteOptions::default())
            .map_err(|e| Error::General(format!("cannot write {STATE_FILE}: {e}")))
    }
}

fn read(path: &Path) -> Result<Vec<Target>> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let doc = serde_json::from_str::<Doc>(&text)
                .map_err(|e| Error::Config(format!("{STATE_FILE} is unreadable: {e}")))?;
            doc.targets.iter().try_for_each(check_target)?;
            Ok(doc.targets)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::General(format!("cannot read {STATE_FILE}: {e}"))),
    }
}

/// A target read from disk must hold the same names `add` accepts: they become `gh` and `glab` arguments.
fn check_target(target: &Target) -> Result<()> {
    let bad = |why: Error| Error::Config(format!("{STATE_FILE} holds a bad target: {why}"));
    let same = |got: String, want: &str| got == want;
    let forge = target.forge;
    let repo_ok = forge.normalize_repo(&target.repo).map_err(bad)?;
    let secret_ok = forge.normalize_secret_name(&target.secret).map_err(bad)?;
    let env_ok = match &target.environment {
        Some(env) => same(forge.normalize_environment(env).map_err(bad)?, env),
        None => true,
    };
    if same(repo_ok, &target.repo) && same(secret_ok, &target.secret) && env_ok {
        Ok(())
    } else {
        Err(Error::Config(format!(
            "{STATE_FILE} holds a target that is not in its usual form: {}",
            target.id()
        )))
    }
}

/// The secret claude-code-action reads for this kind of token.
pub fn default_secret_for(is_api_key: bool) -> &'static str {
    if is_api_key {
        API_KEY_SECRET
    } else {
        OAUTH_SECRET
    }
}
