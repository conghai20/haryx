//! One sync of the vault: commit what changed here, merge what changed elsewhere, push.
//!
//! A text note changed on both sides keeps Git's conflict markers, and this machine's pushes are
//! held until the markers are gone, so they never reach the other machines. Every other edit keeps
//! being committed here and goes out with the resolution. A binary or LFS file cannot carry
//! markers: the remote copy keeps the name and this machine's is saved beside it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::config::{BrainState, BrainStore, ErrorKind, SkippedFile, SyncFailure};
use super::git::{Git, GitError};
use super::scaffold;
use super::stage::{stage, too_large_in_commits};
use crate::locking::FileLock;
use crate::oauth::parse_iso_epoch;

/// Pushes rejected because the remote moved, before giving up until the next sync.
const PUSH_ATTEMPTS: usize = 3;
/// Failed syncs in a row before the background sync starts to wait longer between tries.
const BACKOFF_AFTER: u32 = 3;
const BACKOFF_FIRST_S: f64 = 240.0;
const BACKOFF_MAX_S: f64 = 900.0;
/// Bytes looked at for a NUL when deciding whether a file is binary (git's own heuristic).
const BINARY_SNIFF: usize = 8000;
pub const LOCK_FILE: &str = "haryx-brain.lock";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Up to date with the remote.
    Synced,
    /// Notes with conflict markers; pushes held.
    Conflict(Vec<String>),
    /// Another sync holds the lock.
    Busy,
    Paused,
    NotConfigured,
}

/// The connections' step, run after the merge and before the push with the lock held: it pulls the
/// services' edits into the vault and sends the vault's out, committing what it wrote. The CLI
/// builds it (tokens, runner machine); `None` in tests and when nothing is connected.
pub type Connections<'a> = &'a dyn Fn(&Git) -> Result<bool, GitError>;

/// What one sync needs to know about this machine.
#[derive(Clone)]
pub struct SyncContext<'a> {
    pub store: &'a BrainStore,
    pub exe: &'a Path,
    pub machine: &'a str,
    /// Now, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub now: &'a str,
    pub connections: Option<Connections<'a>>,
}

/// The lock a sync holds; [`is_syncing`] tries it.
pub fn lock_path(vault: &Path) -> PathBuf {
    vault.join(".git").join(LOCK_FILE)
}

/// A sync is running on this vault right now.
pub fn is_syncing(vault: &Path) -> bool {
    if !vault.join(".git").is_dir() {
        return false;
    }
    let mut lock = FileLock::new(lock_path(vault), Duration::ZERO);
    !lock.acquire(Some(Duration::ZERO)).unwrap_or(true)
}

/// The background sync should sit this run out: the last syncs failed, and the wait since then
/// (4 minutes after the third failure, doubling up to 15) is not over. Sync now never waits.
pub fn is_backing_off(state: &BrainState, now: &str) -> bool {
    if state.failed_syncs < BACKOFF_AFTER {
        return false;
    }
    let (Some(failed), Some(now)) = (
        state.last_failed_at.as_deref().and_then(parse_iso_epoch),
        parse_iso_epoch(now),
    ) else {
        return false;
    };
    let doublings = (state.failed_syncs - BACKOFF_AFTER).min(8);
    let wait = (BACKOFF_FIRST_S * f64::from(1_u32 << doublings)).min(BACKOFF_MAX_S);
    // A clock set back must not hold syncs until it catches up.
    (0.0..wait).contains(&(now - failed))
}

/// Sort a git failure into what the user can act on.
pub fn classify(err: &GitError) -> SyncFailure {
    let message = err.to_string();
    let lower = err.stderr().to_lowercase();
    let kind = match err {
        GitError::Missing => ErrorKind::GitMissing,
        GitError::Timeout(_) => ErrorKind::Network,
        GitError::Failed { .. } if lower.contains("'lfs' is not a git command") => {
            ErrorKind::LfsMissing
        }
        GitError::Failed { .. }
            if [
                "gh001",
                "exceeds github's file size limit",
                "size must be less than or equal to",
            ]
            .iter()
            .any(|s| lower.contains(s)) =>
        {
            ErrorKind::TooLarge
        }
        GitError::Failed { .. }
            if lower.contains("lfs")
                && (lower.contains("quota")
                    || lower.contains("exceeded")
                    || lower.contains("budget")) =>
        {
            ErrorKind::LfsQuota
        }
        GitError::Failed { .. }
            if [
                "authentication failed",
                "could not read username",
                "could not read password",
                "terminal prompts disabled",
                "permission to",
                "403",
                "401",
                "repository not found",
            ]
            .iter()
            .any(|s| lower.contains(s)) =>
        {
            ErrorKind::Auth
        }
        GitError::Failed { .. }
            if [
                "could not resolve host",
                "unable to access",
                "connection timed out",
                "network is unreachable",
                "failed to connect",
            ]
            .iter()
            .any(|s| lower.contains(s)) =>
        {
            ErrorKind::Network
        }
        GitError::Failed { .. } => ErrorKind::Other,
    };
    SyncFailure { kind, message }
}

/// Run one sync and record its result in `state.json`.
pub fn sync(ctx: &SyncContext<'_>) -> crate::Result<Outcome> {
    let config = ctx.store.config();
    let Some(vault) = config.path.clone().filter(|p| p.join(".git").is_dir()) else {
        return Ok(Outcome::NotConfigured);
    };
    if config.paused {
        return Ok(Outcome::Paused);
    }
    let mut lock = FileLock::new(lock_path(&vault), Duration::ZERO);
    if !lock.acquire(Some(Duration::ZERO))? {
        return Ok(Outcome::Busy);
    }
    let git = Git::at(&vault);
    let previous = ctx.store.state();
    // A vault set up by an older HaryX gains new lines; the commit below carries them.
    let _ = scaffold::ensure_attributes(&vault);
    let _ = scaffold::ensure_ignore(&vault);
    let mut skipped = None;
    let result = scaffold::ensure_helper(&git, ctx.exe)
        .and_then(|_| run(&git, &config.branch, ctx, &previous, &mut skipped));
    ctx.store.update_state(|s| {
        record(s, &result, ctx.now);
        // Only a sync that staged changes knows what it left out; otherwise the last list stands.
        if let Some(files) = skipped {
            s.skipped_files = files;
        }
    })?;
    lock.release();
    result.map_err(|e| crate::Error::General(classify(&e).message))
}

fn record(state: &mut BrainState, result: &Result<Outcome, GitError>, now: &str) {
    match result {
        Ok(Outcome::Synced) => {
            state.last_sync_at = Some(now.to_owned());
            state.error = None;
            state.failed_syncs = 0;
            state.conflicts.clear();
            state.conflict_since = None;
        }
        Ok(Outcome::Conflict(paths)) => {
            state.error = None;
            state.failed_syncs = 0;
            if state.conflicts.is_empty() || state.conflict_since.is_none() {
                state.conflict_since = Some(now.to_owned());
            }
            state.conflicts = paths.clone();
        }
        Ok(_) => {}
        Err(e) => {
            state.error = Some(classify(e));
            state.failed_syncs = state.failed_syncs.saturating_add(1);
            state.last_failed_at = Some(now.to_owned());
        }
    }
}

/// The sync proper, with the lock held.
fn run(
    git: &Git,
    branch: &str,
    ctx: &SyncContext<'_>,
    previous: &BrainState,
    skipped: &mut Option<Vec<SkippedFile>>,
) -> Result<Outcome, GitError> {
    if git.merging() {
        let mut paths = git.unmerged()?;
        paths.extend(previous.conflicts.iter().cloned());
        paths.sort();
        paths.dedup();
        let marked = with_markers(&git.dir, &paths);
        if !marked.is_empty() {
            return Ok(Outcome::Conflict(marked));
        }
        stage(git)?;
        git.ok(&["commit", "-q", "--no-edit"])?;
    }
    *skipped = Some(commit_local(git, ctx)?);
    let remote = format!("origin/{branch}");
    let mut connections = ctx.connections;
    for _ in 0..PUSH_ATTEMPTS {
        git.ok(&["fetch", "-q", "origin"])?;
        let remote_exists = has_ref(git, &remote);
        if remote_exists
            && count(git, &format!("HEAD..{remote}")) > 0
            && let Some(marked) = merge(git, &remote, ctx)?
        {
            return Ok(Outcome::Conflict(marked));
        }
        // Once a tick, after every machine's edits are in: the connections' writes go out with
        // this push. A connection's own conflict markers are reported by the next tick's check.
        if let Some(step) = connections.take() {
            step(git)?;
        }
        if !has_ref(git, "HEAD") || (remote_exists && count(git, &format!("{remote}..HEAD")) == 0) {
            return Ok(Outcome::Synced);
        }
        if remote_exists {
            refuse_too_large(git, &remote)?;
        }
        let pushed = git.run(&["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")])?;
        if pushed.success() {
            return Ok(Outcome::Synced);
        }
        // "rejected" alone also covers GitHub refusing the content (a large file, a protected
        // branch, a secret), which pushing again cannot fix: only new commits there can.
        let moved = pushed.stderr.contains("rejected")
            && git.ok(&["fetch", "-q", "origin"]).is_ok()
            && count(git, &format!("HEAD..{remote}")) > 0;
        if !moved {
            return Err(GitError::Failed {
                args: "push".into(),
                stderr: pushed.stderr.trim().to_owned(),
            });
        }
    }
    Err(GitError::Failed {
        args: "push".into(),
        stderr: "another machine kept pushing; the next sync tries again".into(),
    })
}

/// Fail before uploading when the unpushed commits hold a file GitHub will refuse. `remote` is
/// already merged, so the reset the message gives keeps every note.
fn refuse_too_large(git: &Git, remote: &str) -> Result<(), GitError> {
    let files = too_large_in_commits(git, &format!("{remote}..HEAD"))?;
    if files.is_empty() {
        return Ok(());
    }
    Err(GitError::Failed {
        args: "push".into(),
        stderr: format!(
            "{} exceeds GitHub's file size limit (100 MB) and is in a commit not pushed yet, so \
             nothing can be pushed. Run 'git reset {remote}' in the vault, then sync: your files \
             stay as they are and are committed again without it",
            files.join(", ")
        ),
    })
}

fn has_ref(git: &Git, name: &str) -> bool {
    git.ok(&["rev-parse", "--verify", "-q", name]).is_ok()
}

/// Commits in `range`; 0 when it cannot be read.
pub fn count(git: &Git, range: &str) -> u64 {
    git.ok(&["rev-list", "--count", range])
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// Commit everything changed here as `<machine>: <time>`, but for the files [`stage`] leaves
/// out, which it returns.
fn commit_local(git: &Git, ctx: &SyncContext<'_>) -> Result<Vec<SkippedFile>, GitError> {
    let skipped = stage(git)?;
    let staged = !git.run(&["diff", "--cached", "--quiet"])?.success();
    if staged {
        git.ok(&[
            "commit",
            "-q",
            "-m",
            &format!("{}: {}", ctx.machine, ctx.now),
        ])?;
    }
    Ok(skipped)
}

/// Merge `remote`. `Some(notes)` when notes kept conflict markers (the merge stays open).
fn merge(git: &Git, remote: &str, ctx: &SyncContext<'_>) -> Result<Option<Vec<String>>, GitError> {
    let out = git.run(&["merge", "-q", "--no-edit", remote])?;
    if out.success() {
        return Ok(None);
    }
    if !git.merging() {
        return Err(GitError::Failed {
            args: format!("merge {remote}"),
            stderr: format!("{}{}", out.stdout.trim(), out.stderr.trim()),
        });
    }
    let date = ctx.now.get(..10).unwrap_or(ctx.now);
    let mut marked = Vec::new();
    for path in git.unmerged()? {
        let full = git.dir.join(&path);
        if is_binary(git, &path, &full) {
            keep_both(git, &path, &full, ctx.machine, date)?;
        } else if has_markers(&full) {
            marked.push(path);
        } else {
            // Changed on one side, deleted on the other: what is in the folder stands.
            git.ok(&["add", "-A", "--", &path])?;
        }
    }
    if !marked.is_empty() {
        return Ok(Some(marked));
    }
    stage(git)?;
    git.ok(&["commit", "-q", "--no-edit"])?;
    Ok(None)
}

/// Stored in LFS, marked `merge=binary` (or `-merge`, as drawings are), or holding a NUL byte.
fn is_binary(git: &Git, path: &str, full: &Path) -> bool {
    let attr = |name: &str| {
        git.ok(&["check-attr", name, "--", path])
            .ok()
            .and_then(|out| out.trim_end().rsplit(": ").next().map(str::to_owned))
            .unwrap_or_default()
    };
    attr("filter") == "lfs"
        || matches!(attr("merge").as_str(), "binary" | "unset")
        || std::fs::read(full).is_ok_and(|bytes| bytes.iter().take(BINARY_SNIFF).any(|b| *b == 0))
}

/// Extensions of two parts, kept whole in a conflict copy's name so the copy opens the same way.
const DOUBLE_EXTENSIONS: &[&str] = &[".excalidraw.md"];

/// `photo.png` → `photo (conflict mac-mini 2026-12-14).png`, beside it;
/// `Plan.excalidraw.md` → `Plan (conflict mac-mini 2026-12-14).excalidraw.md`.
pub fn conflict_copy_name(path: &str, machine: &str, date: &str) -> String {
    let p = Path::new(path);
    let file = p
        .file_name()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let tag = format!("(conflict {machine} {date})");
    let name = match DOUBLE_EXTENSIONS
        .iter()
        .find(|ext| file.len() > ext.len() && file.ends_with(*ext))
    {
        Some(ext) => format!("{} {tag}{ext}", &file[..file.len() - ext.len()]),
        None => match (p.file_stem(), p.extension()) {
            (Some(stem), Some(ext)) => {
                format!("{} {tag}.{}", stem.to_string_lossy(), ext.to_string_lossy())
            }
            _ => format!("{file} {tag}"),
        },
    };
    match p.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => format!("{}/{name}", dir.to_string_lossy().replace('\\', "/")),
        None => name,
    }
}

/// The remote's copy keeps the name; this machine's is saved beside it. Both are checked out from
/// the merge's sides (through the LFS filter), never taken from the folder: git text-merges LFS
/// pointer files, so the folder may hold a marked-up pointer.
fn keep_both(
    git: &Git,
    path: &str,
    full: &Path,
    machine: &str,
    date: &str,
) -> Result<(), GitError> {
    if git.run(&["checkout", "--ours", "--", path])?.success() && full.is_file() {
        let copy = conflict_copy_name(path, machine, date);
        std::fs::copy(full, git.dir.join(&copy)).map_err(|e| GitError::Failed {
            args: format!("copy {path}"),
            stderr: e.to_string(),
        })?;
        git.ok(&["add", "--", &copy])?;
    }
    if git.run(&["checkout", "--theirs", "--", path])?.success() {
        git.ok(&["add", "--", path])?;
    } else {
        // Deleted over there: this machine's copy is already saved beside it.
        git.ok(&["rm", "-q", "--cached", "--ignore-unmatch", "--", path])?;
        let _ = std::fs::remove_file(full);
    }
    Ok(())
}

/// The file holds a conflict block: `<<<<<<< `, `=======`, `>>>>>>> ` lines.
pub fn has_markers(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let lines = || text.lines();
    lines().any(|l| l.starts_with("<<<<<<< ") || l == "<<<<<<<")
        && lines().any(|l| l == "=======")
        && lines().any(|l| l.starts_with(">>>>>>> ") || l == ">>>>>>>")
}

/// Of `paths` (vault-relative), those that still hold markers.
pub fn with_markers(vault: &Path, paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter(|p| has_markers(&vault.join(p)))
        .cloned()
        .collect()
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
