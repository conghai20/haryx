//! Staging for a sync commit: everything changed in the vault, except files GitHub would refuse
//! (over its size limit) and files git cannot read. Those stay on this machine and are reported,
//! so one file never stops the whole vault from syncing.

use std::path::Path;

use super::config::{SkipReason, SkippedFile};
use super::git::{Git, GitError, split_z};

/// GitHub refuses a push holding a file kept in git over 100 MB.
pub const GIT_FILE_LIMIT: u64 = 100_000_000;
/// Git LFS on GitHub takes files up to 2 GB (Free and Pro; larger plans allow more).
pub const LFS_FILE_LIMIT: u64 = 2_000_000_000;

/// `git add -A`, but for files over their limit and files git cannot read. Large files are
/// found from `git status` (sizes only, nothing hashed) and kept out of the add, so a big video
/// is not hashed into `.git` again on every sync. Returns the files left out.
pub fn stage(git: &Git) -> Result<Vec<SkippedFile>, GitError> {
    let mut skipped = too_large(git)?;
    let excludes: Vec<String> = skipped
        .iter()
        .map(|f| format!(":(exclude,literal){}", f.path))
        .collect();
    let mut args = vec!["add", "-A", "--ignore-errors", "--", "."];
    args.extend(excludes.iter().map(String::as_str));
    let out = git.run(&args)?;
    let unreadable = unreadable_paths(&out.stderr);
    if !out.success() && unreadable.is_empty() {
        return Err(GitError::Failed {
            args: "add -A".into(),
            stderr: out.stderr.trim().to_owned(),
        });
    }
    skipped.extend(unreadable.into_iter().map(|path| SkippedFile {
        bytes: size(git, &path).unwrap_or(0),
        path,
        reason: SkipReason::Unreadable,
    }));
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(skipped)
}

/// Changed or new files over the limit for where they would be stored.
fn too_large(git: &Git) -> Result<Vec<SkippedFile>, GitError> {
    let status = git.ok(&[
        "status",
        "--porcelain=v1",
        "-z",
        "--no-renames",
        "--untracked-files=all",
    ])?;
    let files = split_z(&status)
        .into_iter()
        .filter_map(|entry| entry.get(3..).map(str::to_owned))
        .filter_map(|path| size(git, &path).map(|bytes| (path, bytes)))
        .filter(|(_, bytes)| *bytes > GIT_FILE_LIMIT)
        .filter_map(|(path, bytes)| {
            let lfs = in_lfs(git, &path);
            let (limit, reason) = if lfs {
                (LFS_FILE_LIMIT, SkipReason::TooLargeForLfs)
            } else {
                (GIT_FILE_LIMIT, SkipReason::TooLarge)
            };
            (bytes > limit).then_some(SkippedFile {
                path,
                bytes,
                reason,
            })
        })
        .collect();
    Ok(files)
}

/// A regular file's size; `None` for a deleted path or a folder.
fn size(git: &Git, path: &str) -> Option<u64> {
    std::fs::metadata(git.dir.join(path))
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len())
}

/// Paths in git's `error: unable to index file 'notes/a.md'` lines.
fn unreadable_paths(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|line| line.trim().strip_prefix("error: unable to index file "))
        .map(|rest| rest.trim_matches(|c| c == '\'' || c == '"').to_owned())
        .collect()
}

fn in_lfs(git: &Git, path: &str) -> bool {
    git.ok(&["check-attr", "filter", "--", path])
        .is_ok_and(|out| out.trim_end().ends_with(": lfs"))
}

/// The files over GitHub's limit held by the commits in `range`, as `path (150.0 MB)`. [`stage`]
/// keeps such files out of new commits, but one committed by hand or by an older HaryX stays in
/// history after the file is deleted, and GitHub refuses it only once everything is uploaded.
pub fn too_large_in_commits(git: &Git, range: &str) -> Result<Vec<String>, GitError> {
    let filter = format!("--filter=blob:limit={}", GIT_FILE_LIMIT + 1);
    let listed = git.ok(&[
        "rev-list",
        "--objects",
        &filter,
        "--filter-print-omitted",
        range,
    ])?;
    listed
        .lines()
        .filter_map(|line| line.strip_prefix('~'))
        .map(|blob| {
            let bytes = git
                .ok(&["cat-file", "-s", blob])?
                .trim()
                .parse()
                .unwrap_or(0);
            let find = format!("--find-object={blob}");
            let paths = git.ok(&["log", "-m", "-z", "--format=", "--name-only", &find, range])?;
            let path = split_z(&paths)
                .into_iter()
                .next()
                .unwrap_or_else(|| blob.to_owned());
            Ok(format!("{path} ({})", megabytes(bytes)))
        })
        .collect()
}

/// "150.0 MB": a size for messages.
pub fn megabytes(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let mb = bytes as f64 / 1_000_000.0;
    format!("{mb:.1} MB")
}

/// "video.mov (150.0 MB): over GitHub's 100 MB limit for a file; it stays on this machine".
pub fn describe(file: &SkippedFile) -> String {
    let size = if file.bytes > 0 {
        format!(" ({})", megabytes(file.bytes))
    } else {
        String::new()
    };
    let why = match file.reason {
        SkipReason::TooLarge => {
            "over GitHub's 100 MB limit for a file; it stays on this machine. Store its type in \
             LFS (.gitattributes) or move it out of the vault"
        }
        SkipReason::TooLargeForLfs => {
            "over Git LFS's 2 GB limit for a file; it stays on this machine"
        }
        SkipReason::Unreadable => "git cannot read it (permissions or a locked file)",
        SkipReason::NotionLink => {
            "not copied from Notion; the note keeps Notion's link, which expires within the hour"
        }
    };
    format!("{}{size}: {why}", file.path)
}

/// The skipped files still in the vault, so a file the user deleted stops being reported before
/// the next sync.
pub fn still_skipped(vault: &Path, files: &[SkippedFile]) -> Vec<SkippedFile> {
    files
        .iter()
        .filter(|f| vault.join(&f.path).exists())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_paths_come_from_index_errors() {
        let stderr = "error: open(\"a b.md\"): Permission denied\n\
                      error: unable to index file 'a b.md'\n\
                      fatal: adding files failed\n";
        assert_eq!(unreadable_paths(stderr), vec!["a b.md"]);
        assert!(unreadable_paths("").is_empty());
    }

    #[test]
    fn describe_names_the_file_size_and_reason() {
        let file = SkippedFile {
            path: "video.mov".into(),
            bytes: 150_000_000,
            reason: SkipReason::TooLarge,
        };
        assert!(describe(&file).starts_with("video.mov (150.0 MB): over GitHub's 100 MB"));
        let unknown = SkippedFile {
            bytes: 0,
            reason: SkipReason::NotionLink,
            ..file
        };
        assert!(describe(&unknown).starts_with("video.mov: not copied from Notion"));
    }

    #[test]
    fn megabytes_has_one_decimal() {
        assert_eq!(megabytes(150_000_000), "150.0 MB");
    }
}
