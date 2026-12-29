//! `haryx brain init <path> --repo <url>`: turn the folder the user chose into the vault repository,
//! or clone the repository into it, and write the files every vault carries.

use std::path::{Path, PathBuf};

use super::git::{Git, GitError};

/// Lines `.gitignore` must hold: Obsidian's per-device layout, its trash, OS litter, and files still
/// being written (HaryX's own profile export is `<name>.partial` until it is complete).
pub const GITIGNORE: &[&str] = &[
    ".obsidian/workspace*.json",
    ".trash/",
    ".DS_Store",
    "Thumbs.db",
    "*.partial",
];

/// Attachment types stored in Git LFS. SVG is text and stays in git.
pub const LFS_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "heic", "pdf", "mp3", "m4a", "wav", "ogg", "mp4", "mov",
    "webm", "zip",
];

/// Excalidraw drawings: a text merge would put conflict markers inside the scene and the drawing
/// would no longer open, so a drawing changed on two machines keeps both copies, as images do.
pub const DRAWING_ATTRIBUTES: &[&str] =
    &["*.excalidraw.md merge=binary", "*.excalidraw merge=binary"];

/// The rules for anything that writes to the vault besides Obsidian: `AGENTS.md` at the vault's
/// root for cloud agents, and the body of the `second-brain` skill for local ones.
pub const RULES: &str = "\
## Writing to this vault

This folder is an Obsidian vault, synced to GitHub by HaryX every two minutes.

- Read and search anywhere in the vault.
- If the vault has its own conventions (an index note such as `Home.md`, a `_templates/` folder),
  follow them: they win over the defaults below.
- Otherwise write new notes under `inbox/`, named `YYYY-MM-DD <title>.md`. Edit an existing note
  only when asked to.
- `_workflows/` holds workflows HaryX gives you as skills. Do not edit them unless asked to.
- Never touch `.obsidian/`. Never rewrite a note's properties block (the `---` block at the top).
- Attachments (images, PDFs, recordings) go in `attachments/`.
- New drawings go in `drawings/` as plain `.excalidraw` files (Excalidraw's scene JSON). Never edit
  the drawing block of an `.excalidraw.md` note.
- The vault may also be kept in step with Notion: write plain Markdown (headings, lists, links,
  tables, code) so a note reads the same in both. A `.haryx/` folder is HaryX's; leave it alone.
- Never commit or push: HaryX syncs. A note with `<<<<<<<` / `>>>>>>>` lines has a sync conflict;
  leave it to the user unless asked to resolve it.
";

pub const AGENTS_MD_TITLE: &str = "# Second brain\n\n";

pub const INIT_MESSAGE: &str = "HaryX: set up the second brain";

#[derive(Debug, thiserror::Error)]
pub enum InitError {
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("{0}")]
    Io(String),
}

pub type InitResult<T> = std::result::Result<T, InitError>;

/// The repository as git takes it: `owner/name` becomes the GitHub HTTPS URL. HTTPS URLs, `file://`
/// URLs and absolute paths (a bare repository on disk) pass as given. SSH is refused: it would go
/// around the HaryX credential helper.
pub fn normalize_repo(repo: &str) -> InitResult<String> {
    let repo = repo.trim();
    let shorthand = repo.split('/').collect::<Vec<_>>();
    if shorthand.len() == 2
        && shorthand.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
    {
        let name = shorthand[1].trim_end_matches(".git");
        return Ok(format!("https://github.com/{}/{name}.git", shorthand[0]));
    }
    if repo.starts_with("https://") || repo.starts_with("file://") || Path::new(repo).is_absolute()
    {
        return Ok(repo.to_owned());
    }
    Err(InitError::Refused(format!(
        "'{repo}' is not a repository: give owner/name or an https:// URL"
    )))
}

/// The `credential.helper` value that points git at this HaryX.
pub fn helper_command(exe: &Path) -> String {
    let exe = exe.to_string_lossy().replace('\\', "/");
    format!("!\"{exe}\" brain git-credential")
}

/// The HaryX binary the credential helper and the scheduled task run: the console build beside a
/// windowless one, so git can read its answer.
pub fn haryx_exe() -> InitResult<PathBuf> {
    let exe = std::env::current_exe()
        .map_err(|e| InitError::Io(format!("cannot find the haryx program: {e}")))?;
    let console = exe.with_file_name(if cfg!(windows) { "haryx.exe" } else { "haryx" });
    let windowless = exe
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("haryxw.exe"));
    Ok(if windowless && console.is_file() {
        console
    } else {
        exe
    })
}

/// Point the vault's own config at `exe` for credentials: the user's global helpers are reset for
/// this repository only. Rewritten when the program moved. Returns whether it changed anything.
pub fn ensure_helper(git: &Git, exe: &Path) -> Result<bool, GitError> {
    let want = helper_command(exe);
    let have = git
        .ok(&["config", "--local", "--get-all", "credential.helper"])
        .unwrap_or_default();
    if have.lines().collect::<Vec<_>>() == ["", want.as_str()] {
        return Ok(false);
    }
    let _ = git.ok(&["config", "--local", "--unset-all", "credential.helper"]);
    git.ok(&["config", "--local", "credential.helper", ""])?;
    git.ok(&["config", "--local", "--add", "credential.helper", &want])?;
    Ok(true)
}

fn io(path: &Path, e: std::io::Error) -> InitError {
    InitError::Io(format!("{}: {e}", path.display()))
}

/// Append the lines `text` lacks; `true` when the file changed.
fn ensure_lines(path: &Path, lines: &[String]) -> InitResult<bool> {
    let current = std::fs::read_to_string(path).unwrap_or_default();
    let have: Vec<&str> = current.lines().map(str::trim).collect();
    let missing: Vec<&String> = lines
        .iter()
        .filter(|l| !have.contains(&l.as_str()))
        .collect();
    if missing.is_empty() {
        return Ok(false);
    }
    let mut text = current.clone();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in missing {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(path, text).map_err(|e| io(path, e))?;
    Ok(true)
}

/// Write `.gitignore`, `.gitattributes` and `AGENTS.md` where they are missing or incomplete.
/// Existing lines and an existing `AGENTS.md` are kept.
pub fn write_files(vault: &Path) -> InitResult<()> {
    ensure_ignore(vault)?;
    ensure_attributes(vault)?;
    let agents = vault.join("AGENTS.md");
    if !agents.exists() {
        std::fs::write(&agents, format!("{AGENTS_MD_TITLE}{RULES}")).map_err(|e| io(&agents, e))?;
    }
    Ok(())
}

/// Add the [`GITIGNORE`] lines `.gitignore` lacks, on every sync as [`ensure_attributes`] does.
pub fn ensure_ignore(vault: &Path) -> InitResult<bool> {
    let lines: Vec<String> = GITIGNORE.iter().map(|s| (*s).to_owned()).collect();
    ensure_lines(&vault.join(".gitignore"), &lines)
}

/// Add the LFS and drawing lines `.gitattributes` lacks (run on every sync, so a vault set up by an
/// older HaryX gains new ones). `true` when the file changed.
pub fn ensure_attributes(vault: &Path) -> InitResult<bool> {
    let lines: Vec<String> = LFS_EXTENSIONS
        .iter()
        .flat_map(|ext| {
            [ext.to_string(), ext.to_uppercase()]
                .map(|e| format!("*.{e} filter=lfs diff=lfs merge=lfs -text"))
        })
        .chain(DRAWING_ATTRIBUTES.iter().map(|l| (*l).to_owned()))
        .collect();
    ensure_lines(&vault.join(".gitattributes"), &lines)
}

/// What [`init`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Initialized {
    pub path: PathBuf,
    pub repo: String,
    pub branch: String,
    /// The folder was cloned into rather than turned into a repository.
    pub cloned: bool,
}

/// Set the vault up. `path` is the user's choice; nothing here invents one.
pub fn init(
    path: &Path,
    repo: &str,
    branch: &str,
    exe: &Path,
    machine: &str,
) -> InitResult<Initialized> {
    let repo = normalize_repo(repo)?;
    if path.as_os_str().is_empty() {
        return Err(InitError::Refused("choose the vault folder first".into()));
    }
    let path = std::path::absolute(path).map_err(|e| io(path, e))?;
    let empty_or_new = match std::fs::read_dir(&path) {
        Ok(mut entries) => entries.next().is_none(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !path.parent().is_some_and(Path::is_dir) {
                return Err(InitError::Refused(format!(
                    "{} does not exist, and neither does the folder it would go in",
                    path.display()
                )));
            }
            true
        }
        Err(e) => return Err(io(&path, e)),
    };
    let git = Git::at(&path);
    let cloned = if path.join(".git").exists() {
        let origin = git.config("remote.origin.url").unwrap_or_default();
        if origin != repo {
            return Err(InitError::Refused(format!(
                "{} is already a git repository{}; choose another folder",
                path.display(),
                if origin.is_empty() {
                    String::new()
                } else {
                    format!(" of {origin}")
                }
            )));
        }
        false
    } else if empty_or_new {
        // Only HaryX's helper, from the first request: a global one may hold another GitHub login.
        let helper = format!("credential.helper={}", helper_command(exe));
        Git::at(path.parent().unwrap_or(Path::new("."))).ok(&[
            "-c",
            "core.autocrlf=false",
            "-c",
            "credential.helper=",
            "-c",
            &helper,
            "clone",
            "--origin",
            "origin",
            &repo,
            &path.to_string_lossy(),
        ])?;
        true
    } else {
        git.ok(&["init", "--initial-branch", branch])?;
        git.ok(&["remote", "add", "origin", &repo])?;
        false
    };
    let branch = prepare(&git, branch, exe, machine)?;
    write_files(&path)?;
    finish(&git, &branch)?;
    Ok(Initialized {
        path,
        repo,
        branch,
        cloned,
    })
}

/// Point this machine at another folder for the same vault: an empty or new folder (cloned into)
/// or a copy of the same repository. A folder of other files is refused, so a move never pushes
/// them into the vault.
pub fn move_to(
    path: &Path,
    repo: &str,
    branch: &str,
    exe: &Path,
    machine: &str,
) -> InitResult<Initialized> {
    let has_files = std::fs::read_dir(path).is_ok_and(|mut e| e.next().is_some());
    if has_files && !path.join(".git").exists() {
        return Err(InitError::Refused(format!(
            "{} already has files; choose an empty folder or a copy of the vault",
            path.display()
        )));
    }
    init(path, repo, branch, exe, machine)
}

/// Take HaryX out of the vault's credential helpers (on disconnect or a move): the folder becomes
/// an ordinary repository that uses the user's own helpers again.
pub fn remove_helper(git: &Git) -> Result<(), GitError> {
    let _ = git.ok(&["config", "--local", "--unset-all", "credential.helper"]);
    Ok(())
}

/// Local config for a vault: LFS hooks, the credential helper, a commit identity when the user has
/// none. Returns the branch the vault is on.
fn prepare(git: &Git, branch: &str, exe: &Path, machine: &str) -> InitResult<String> {
    git.ok(&["lfs", "install", "--local"])?;
    // Notes stay byte-identical on every machine: Git for Windows' default `core.autocrlf=true`
    // would check them out with CRLF, and Obsidian writes LF, so every line would churn.
    git.ok(&["config", "--local", "core.autocrlf", "false"])?;
    ensure_helper(git, exe)?;
    if git.config("user.email").is_none() {
        git.ok(&[
            "config",
            "--local",
            "user.email",
            "second-brain@haryx.local",
        ])?;
    }
    if git.config("user.name").is_none() {
        git.ok(&[
            "config",
            "--local",
            "user.name",
            &format!("HaryX ({machine})"),
        ])?;
    }
    // A clone of an empty repository has no commit yet and whatever branch name git defaults to.
    let has_commit = git.ok(&["rev-parse", "--verify", "-q", "HEAD"]).is_ok();
    if has_commit {
        return Ok(git.ok(&["symbolic-ref", "--short", "HEAD"])?);
    }
    git.ok(&["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")])?;
    Ok(branch.to_owned())
}

/// The files every vault carries, which HaryX writes.
const OWN_FILES: &[&str] = &[".gitignore", ".gitattributes", "AGENTS.md"];

/// Obsidian's settings folder: the vault's settings already on GitHub win over a new folder's.
const OBSIDIAN_DIR: &str = ".obsidian/";
/// Where this folder's own copy of a replaced settings file is kept, inside `.git`.
const SETTINGS_BACKUP: &str = "haryx-init-backup";

/// Settle a merge whose only conflicts are in HaryX's own files (an older HaryX wrote them with
/// fewer lines) or Obsidian's settings: line files keep the remote's lines plus this folder's
/// others, `AGENTS.md` and `.obsidian/` files keep the remote's (this folder's settings are saved
/// under `.git/haryx-init-backup/`). `false` when a note conflicts (left for the caller to abort).
fn settle_own_files(git: &Git) -> InitResult<bool> {
    let unmerged = git.unmerged()?;
    let settled = |p: &String| OWN_FILES.contains(&p.as_str()) || p.starts_with(OBSIDIAN_DIR);
    if unmerged.is_empty() || !unmerged.iter().all(settled) {
        return Ok(false);
    }
    let stage = |n: u8, path: &str| {
        git.run(&["show", &format!(":{n}:{path}")])
            .ok()
            .filter(|o| o.success())
            .map(|o| o.stdout)
            .unwrap_or_default()
    };
    for path in &unmerged {
        let theirs = stage(3, path);
        if path.starts_with(OBSIDIAN_DIR) {
            let backup = git.git_dir().join(SETTINGS_BACKUP).join(path);
            if let Some(dir) = backup.parent() {
                std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
            }
            std::fs::write(&backup, stage(2, path)).map_err(|e| io(&backup, e))?;
        }
        let text = if path == "AGENTS.md" || path.starts_with(OBSIDIAN_DIR) {
            theirs
        } else {
            let mut out = theirs.clone();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            let have: std::collections::HashSet<&str> = theirs.lines().collect();
            for line in stage(2, path).lines().filter(|l| !have.contains(l)) {
                out.push_str(line);
                out.push('\n');
            }
            out
        };
        let full = git.dir.join(path);
        std::fs::write(&full, text).map_err(|e| io(&full, e))?;
        git.ok(&["add", "--", path])?;
    }
    git.ok(&["commit", "-q", "--no-edit"])?;
    Ok(true)
}

/// Commit what is in the folder, take in what the remote already has, push.
fn finish(git: &Git, branch: &str) -> InitResult<()> {
    git.ok(&["add", "-A"])?;
    let staged = !git.run(&["diff", "--cached", "--quiet"])?.success();
    if staged {
        git.ok(&["commit", "-q", "-m", INIT_MESSAGE])?;
    }
    git.ok(&["fetch", "origin"])?;
    let remote = format!("origin/{branch}");
    let remote_has_branch = git.ok(&["rev-parse", "--verify", "-q", &remote]).is_ok();
    if remote_has_branch {
        let merged = git.run(&["merge", "--no-edit", "--allow-unrelated-histories", &remote])?;
        if !merged.success() && !settle_own_files(git)? {
            let clashing = git.unmerged().unwrap_or_default();
            let _ = git.run(&["merge", "--abort"]);
            return Err(InitError::Refused(format!(
                "the folder and {remote} both have these files with different contents: {}; \
                 move them out of the folder and run init again",
                clashing
                    .iter()
                    .filter(|p| !OWN_FILES.contains(&p.as_str()) && !p.starts_with(OBSIDIAN_DIR))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
    }
    let has_commit = git.ok(&["rev-parse", "--verify", "-q", "HEAD"]).is_ok();
    if has_commit {
        git.ok(&["push", "-u", "origin", branch])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_shorthand_becomes_a_github_url_and_ssh_is_refused() {
        assert_eq!(
            normalize_repo("conghai20/second-brain").unwrap(),
            "https://github.com/conghai20/second-brain.git"
        );
        assert_eq!(
            normalize_repo("a/b.git").unwrap(),
            "https://github.com/a/b.git"
        );
        assert!(normalize_repo("https://github.com/a/b.git").is_ok());
        assert!(normalize_repo("git@github.com:a/b.git").is_err());
        assert!(normalize_repo("just-a-name").is_err());
    }

    #[test]
    fn helper_command_quotes_the_program_with_forward_slashes() {
        assert_eq!(
            helper_command(Path::new(r"C:\Program Files\HaryX\haryx.exe")),
            "!\"C:/Program Files/HaryX/haryx.exe\" brain git-credential"
        );
    }

    #[test]
    fn write_files_adds_missing_lines_and_keeps_the_users() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".gitignore"), "secret/\n.DS_Store").unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "mine\n").unwrap();
        write_files(dir.path()).unwrap();
        let ignore = std::fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert!(ignore.starts_with("secret/\n.DS_Store\n"), "{ignore}");
        assert_eq!(ignore.matches(".DS_Store").count(), 1);
        assert!(ignore.contains(".obsidian/workspace*.json"));
        let attrs = std::fs::read_to_string(dir.path().join(".gitattributes")).unwrap();
        assert!(attrs.contains("*.pdf filter=lfs diff=lfs merge=lfs -text"));
        assert!(attrs.contains("*.PNG filter=lfs"));
        assert!(!attrs.contains("svg"));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap(),
            "mine\n"
        );
        write_files(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".gitattributes")).unwrap(),
            attrs,
            "a second run changes nothing"
        );
    }
}
