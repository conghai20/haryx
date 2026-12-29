//! Two machines on one bare repository, with the real `git` and `git-lfs`.

use std::path::{Path, PathBuf};

use super::*;
use crate::brain::config::{BrainConfig, BrainStore};
use crate::brain::scaffold::{self, InitError};

struct Machine {
    name: &'static str,
    store: BrainStore,
    vault: PathBuf,
}

impl Machine {
    fn sync(&self) -> Outcome {
        self.sync_at("2026-12-14T09:00:00Z")
    }

    fn sync_at(&self, now: &str) -> Outcome {
        let ctx = SyncContext {
            store: &self.store,
            exe: Path::new("/usr/local/bin/haryx"),
            machine: self.name,
            now,
            connections: None,
        };
        sync(&ctx).unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        let full = self.vault.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.vault.join(path)).unwrap_or_default()
    }
}

fn bare(root: &Path) -> String {
    let path = root.join("remote.git");
    Git::at(root)
        .ok(&[
            "init",
            "-q",
            "--bare",
            "--initial-branch",
            "main",
            &path.to_string_lossy(),
        ])
        .unwrap();
    path.to_string_lossy().into_owned()
}

fn machine(root: &Path, name: &'static str, repo: &str) -> Machine {
    let home = root.join(name);
    std::fs::create_dir_all(&home).unwrap();
    let vault = home.join("Vault");
    let done = scaffold::init(
        &vault,
        repo,
        "main",
        Path::new("/usr/local/bin/haryx"),
        name,
    )
    .unwrap();
    let store = BrainStore::at(&home.join("store"));
    store
        .save_config(&BrainConfig {
            path: Some(done.path.clone()),
            branch: done.branch,
            ..BrainConfig::default()
        })
        .unwrap();
    Machine {
        name,
        store,
        vault: done.path,
    }
}

/// What the remote's `main` holds at `path`.
fn remote_file(repo: &str, path: &str) -> Option<String> {
    Git::at(repo).ok(&["show", &format!("main:{path}")]).ok()
}

#[test]
fn init_needs_a_folder_and_refuses_another_repository() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let exe = Path::new("/x/haryx");
    let err = scaffold::init(Path::new(""), &repo, "main", exe, "m").unwrap_err();
    assert!(matches!(err, InitError::Refused(_)), "{err}");
    let err =
        scaffold::init(&root.path().join("no/such/Vault"), &repo, "main", exe, "m").unwrap_err();
    assert!(err.to_string().contains("does not exist"), "{err}");

    let other = root.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    Git::at(&other).ok(&["init", "-q"]).unwrap();
    std::fs::write(other.join("a.md"), "a").unwrap();
    let err = scaffold::init(&other, &repo, "main", exe, "m").unwrap_err();
    assert!(
        err.to_string().contains("already a git repository"),
        "{err}"
    );
}

#[test]
fn init_turns_a_folder_of_notes_into_the_vault_and_pushes() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let notes = root.path().join("Personal Vault");
    std::fs::create_dir_all(notes.join(".obsidian")).unwrap();
    std::fs::write(notes.join("Ideas.md"), "# Ideas\n").unwrap();
    std::fs::write(notes.join(".obsidian/workspace.json"), "{}").unwrap();
    let done = scaffold::init(&notes, &repo, "main", Path::new("/opt/haryx"), "mac").unwrap();
    assert!(!done.cloned);
    assert_eq!(remote_file(&repo, "Ideas.md").as_deref(), Some("# Ideas"));
    assert!(remote_file(&repo, "AGENTS.md").unwrap().contains("inbox/"));
    assert!(
        remote_file(&repo, ".gitattributes")
            .unwrap()
            .contains("*.png filter=lfs")
    );
    assert_eq!(
        remote_file(&repo, ".obsidian/workspace.json"),
        None,
        "ignored"
    );
    assert_eq!(
        Git::at(&notes).config("core.autocrlf").as_deref(),
        Some("false")
    );
    let helpers = Git::at(&notes)
        .ok(&["config", "--local", "--get-all", "credential.helper"])
        .unwrap();
    assert_eq!(helpers, "\n!\"/opt/haryx\" brain git-credential");

    // The same folder again is accepted (same origin), a second machine clones.
    scaffold::init(&notes, &repo, "main", Path::new("/opt/haryx"), "mac").unwrap();
    let other = machine(root.path(), "pc", &repo);
    assert_eq!(other.read("Ideas.md"), "# Ideas\n");
}

#[test]
fn init_from_notes_into_a_vault_an_older_haryx_made_merges_its_own_files() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    // An older HaryX: .gitattributes without the drawing lines, and the user's own ignore line.
    let a = machine(root.path(), "mac", &repo);
    let attrs = a.vault.join(".gitattributes");
    let old: String = std::fs::read_to_string(&attrs)
        .unwrap()
        .lines()
        .filter(|l| !l.contains("excalidraw"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&attrs, old).unwrap();
    a.write(".gitignore", &format!("{}mine/\n", a.read(".gitignore")));
    a.write("AGENTS.md", "# Second brain\n\nmy own rules\n");
    a.write("From mac.md", "mac\n");
    a.write(".obsidian/app.json", "{\"theme\":\"mac\"}");
    let git = Git::at(&a.vault);
    git.ok(&["add", "-A"]).unwrap();
    git.ok(&["commit", "-q", "-m", "old"]).unwrap();
    git.ok(&["push", "-q", "origin", "main"]).unwrap();

    let notes = root.path().join("New Mac Notes");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("Ideas.md"), "# Ideas\n").unwrap();
    std::fs::create_dir_all(notes.join(".obsidian")).unwrap();
    std::fs::write(notes.join(".obsidian/app.json"), "{\"theme\":\"new\"}").unwrap();
    scaffold::init(&notes, &repo, "main", Path::new("/opt/haryx"), "mac2").unwrap();
    assert_eq!(
        std::fs::read_to_string(notes.join(".obsidian/app.json")).unwrap(),
        "{\"theme\":\"mac\"}",
        "the vault's settings win"
    );
    assert_eq!(
        std::fs::read_to_string(notes.join(".git/haryx-init-backup/.obsidian/app.json")).unwrap(),
        "{\"theme\":\"new\"}",
        "this folder's are kept aside"
    );

    let attrs = remote_file(&repo, ".gitattributes").unwrap();
    assert!(attrs.contains("*.excalidraw.md merge=binary") && attrs.contains("*.png filter=lfs"));
    assert!(remote_file(&repo, ".gitignore").unwrap().contains("mine/"));
    assert_eq!(
        remote_file(&repo, "AGENTS.md").as_deref(),
        Some("# Second brain\n\nmy own rules")
    );
    assert_eq!(remote_file(&repo, "Ideas.md").as_deref(), Some("# Ideas"));
    assert_eq!(remote_file(&repo, "From mac.md").as_deref(), Some("mac"));
}

#[test]
fn init_still_refuses_a_note_that_differs_on_both_sides() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    a.write("Ideas.md", "remote\n");
    a.sync();
    let notes = root.path().join("Other");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("Ideas.md"), "here\n").unwrap();
    std::fs::write(notes.join(".gitattributes"), "*.x binary\n").unwrap();
    let err = scaffold::init(&notes, &repo, "main", Path::new("/x"), "pc").unwrap_err();
    let err = err.to_string();
    assert!(err.contains("Ideas.md"), "{err}");
    assert!(
        !err.contains(".gitattributes"),
        "HaryX's own files are not the user's to move: {err}"
    );
}

#[test]
fn edits_travel_both_ways() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let b = machine(root.path(), "pc", &repo);
    a.write("inbox/2026-12-14 A.md", "from a\n");
    assert_eq!(a.sync(), Outcome::Synced);
    b.write("B.md", "from b\n");
    assert_eq!(b.sync(), Outcome::Synced);
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(a.read("B.md"), "from b\n");
    assert_eq!(b.read("inbox/2026-12-14 A.md"), "from a\n");
    let log = Git::at(&a.vault).ok(&["log", "--format=%s"]).unwrap();
    assert!(log.contains("pc: 2026-12-14T09:00:00Z"), "{log}");
    let state = a.store.state();
    assert_eq!(state.last_sync_at.as_deref(), Some("2026-12-14T09:00:00Z"));
    assert_eq!((state.failed_syncs, state.error), (0, None));
}

#[test]
fn a_text_conflict_keeps_markers_and_holds_the_push_until_they_are_gone() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let b = machine(root.path(), "pc", &repo);
    a.write("Note.md", "base\n");
    a.sync();
    b.sync();
    a.write("Note.md", "from a\n");
    assert_eq!(a.sync(), Outcome::Synced);
    b.write("Note.md", "from b\n");
    b.write("Other.md", "unrelated\n");
    assert_eq!(b.sync(), Outcome::Conflict(vec!["Note.md".into()]));
    let text = b.read("Note.md");
    assert!(text.contains("<<<<<<< ") && text.contains("from a") && text.contains("from b"));
    assert_eq!(remote_file(&repo, "Other.md"), None, "push held");
    assert_eq!(b.store.state().conflicts, vec!["Note.md".to_owned()]);
    let since = b.store.state().conflict_since.clone();
    assert_eq!(since.as_deref(), Some("2026-12-14T09:00:00Z"));

    // Still marked: still held, and new edits keep waiting.
    b.write("Third.md", "more\n");
    assert_eq!(
        b.sync_at("2026-12-15T10:00:00Z"),
        Outcome::Conflict(vec!["Note.md".into()])
    );
    assert_eq!(remote_file(&repo, "Third.md"), None);
    assert_eq!(
        b.store.state().conflict_since,
        since,
        "held since the first conflict"
    );

    b.write("Note.md", "from a and b\n");
    assert_eq!(b.sync(), Outcome::Synced);
    assert_eq!(
        remote_file(&repo, "Note.md").as_deref(),
        Some("from a and b")
    );
    assert_eq!(remote_file(&repo, "Other.md").as_deref(), Some("unrelated"));
    assert_eq!(remote_file(&repo, "Third.md").as_deref(), Some("more"));
    assert!(b.store.state().conflicts.is_empty());
    assert_eq!(b.store.state().conflict_since, None);
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(a.read("Note.md"), "from a and b\n");
}

#[test]
fn a_binary_conflict_keeps_the_remote_copy_and_saves_this_one_beside_it() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let b = machine(root.path(), "pc", &repo);
    a.write("attachments/photo.png", "\u{0}png base");
    a.sync();
    b.sync();
    a.write("attachments/photo.png", "\u{0}png from a");
    assert_eq!(a.sync(), Outcome::Synced);
    b.write("attachments/photo.png", "\u{0}png from b");
    assert_eq!(b.sync_at("2026-12-15T08:00:00Z"), Outcome::Synced);
    assert_eq!(b.read("attachments/photo.png"), "\u{0}png from a");
    assert_eq!(
        b.read("attachments/photo (conflict pc 2026-12-15).png"),
        "\u{0}png from b"
    );
    let pointer = remote_file(&repo, "attachments/photo.png").unwrap();
    assert!(
        pointer.starts_with("version https://git-lfs"),
        "stored in LFS: {pointer}"
    );
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(
        a.read("attachments/photo (conflict pc 2026-12-15).png"),
        "\u{0}png from b"
    );
}

#[test]
fn a_drawing_changed_on_both_machines_keeps_both_copies_intact() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let b = machine(root.path(), "pc", &repo);
    let drawing = |who: &str| {
        format!(
            "---\nexcalidraw-plugin: parsed\n---\n# Drawing\n```compressed-json\nN4Ig{who}lAJYOmwA\n```\n"
        )
    };
    a.write("Plan.excalidraw.md", &drawing("base"));
    a.write(
        "drawings/Flow.excalidraw",
        "{\"type\":\"excalidraw\",\"elements\":[]}\n",
    );
    a.sync();
    b.sync();
    a.write("Plan.excalidraw.md", &drawing("fromA"));
    a.write(
        "drawings/Flow.excalidraw",
        "{\"type\":\"excalidraw\",\"elements\":[1]}\n",
    );
    assert_eq!(a.sync(), Outcome::Synced);
    b.write("Plan.excalidraw.md", &drawing("fromB"));
    b.write(
        "drawings/Flow.excalidraw",
        "{\"type\":\"excalidraw\",\"elements\":[2]}\n",
    );
    assert_eq!(
        b.sync_at("2026-12-15T08:00:00Z"),
        Outcome::Synced,
        "no markers, no held push"
    );
    assert_eq!(b.read("Plan.excalidraw.md"), drawing("fromA"));
    assert_eq!(
        b.read("Plan (conflict pc 2026-12-15).excalidraw.md"),
        drawing("fromB")
    );
    assert!(
        b.read("drawings/Flow (conflict pc 2026-12-15).excalidraw")
            .contains("[2]")
    );
    assert!(b.read("drawings/Flow.excalidraw").contains("[1]"));
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(
        a.read("Plan (conflict pc 2026-12-15).excalidraw.md"),
        drawing("fromB")
    );
}

#[test]
fn a_vault_from_an_older_haryx_gains_the_drawing_attributes_on_sync() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let attrs = a.vault.join(".gitattributes");
    let old: String = std::fs::read_to_string(&attrs)
        .unwrap()
        .lines()
        .filter(|l| !l.contains("excalidraw"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&attrs, old).unwrap();
    a.sync();
    assert!(
        remote_file(&repo, ".gitattributes")
            .unwrap()
            .contains("*.excalidraw.md merge=binary")
    );
}

#[test]
fn a_move_clones_or_adopts_a_copy_but_refuses_a_folder_of_other_files() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    a.write("Note.md", "n\n");
    a.sync();
    let exe = Path::new("/x/haryx");

    let busy = root.path().join("busy");
    std::fs::create_dir_all(&busy).unwrap();
    std::fs::write(busy.join("other.txt"), "x").unwrap();
    let err = scaffold::move_to(&busy, &repo, "main", exe, "mac").unwrap_err();
    assert!(err.to_string().contains("already has files"), "{err}");

    let fresh = root.path().join("Moved");
    let done = scaffold::move_to(&fresh, &repo, "main", exe, "mac").unwrap();
    assert!(done.cloned);
    assert_eq!(
        std::fs::read_to_string(fresh.join("Note.md")).unwrap(),
        "n\n"
    );
    // The old copy is accepted too.
    assert!(scaffold::move_to(&a.vault, &repo, "main", exe, "mac").is_ok());

    scaffold::remove_helper(&Git::at(&a.vault)).unwrap();
    let local = Git::at(&a.vault).ok(&["config", "--local", "--get-all", "credential.helper"]);
    assert!(
        local.is_err(),
        "no HaryX helper left in the vault: {local:?}"
    );
    a.store.forget().unwrap();
    assert_eq!(a.store.config().path, None);
    assert!(a.store.state().agents_linked.is_empty());
}

#[test]
fn paused_and_unconfigured_do_nothing() {
    let root = tempfile::tempdir().unwrap();
    let store = BrainStore::at(root.path());
    let ctx = SyncContext {
        store: &store,
        exe: Path::new("/x"),
        machine: "m",
        now: "t",
        connections: None,
    };
    assert_eq!(sync(&ctx).unwrap(), Outcome::NotConfigured);
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let mut config = a.store.config();
    config.paused = true;
    a.store.save_config(&config).unwrap();
    a.write("x.md", "x");
    assert_eq!(a.sync(), Outcome::Paused);
    assert_eq!(remote_file(&repo, "x.md"), None);
}

#[test]
fn a_failed_sync_is_recorded_and_counted() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    std::fs::rename(&repo, root.path().join("gone.git")).unwrap();
    let ctx = SyncContext {
        store: &a.store,
        exe: Path::new("/x"),
        machine: "mac",
        now: "t",
        connections: None,
    };
    assert!(sync(&ctx).is_err());
    assert!(sync(&ctx).is_err());
    let state = a.store.state();
    assert_eq!(state.failed_syncs, 2);
    assert!(state.error.is_some());
}

#[test]
fn errors_are_sorted_into_what_the_user_can_act_on() {
    let failed = |stderr: &str| GitError::Failed {
        args: "push".into(),
        stderr: stderr.into(),
    };
    let kind = |e: GitError| classify(&e).kind;
    assert_eq!(kind(GitError::Missing), ErrorKind::GitMissing);
    assert_eq!(
        kind(failed("git: 'lfs' is not a git command. See 'git --help'.")),
        ErrorKind::LfsMissing
    );
    assert_eq!(
        kind(failed(
            "batch response: This repository is over its data quota. LFS"
        )),
        ErrorKind::LfsQuota
    );
    assert_eq!(
        kind(failed(
            "fatal: could not read Username for 'https://github.com': terminal prompts disabled"
        )),
        ErrorKind::Auth
    );
    assert_eq!(
        kind(failed(
            "fatal: unable to access 'https://github.com/a/b.git/': Could not resolve host"
        )),
        ErrorKind::Network
    );
    assert_eq!(
        kind(failed(
            "remote: error: File big.bin is 150.00 MB; this exceeds GitHub's file size limit of \
             100.00 MB\nremote: error: GH001: Large files detected."
        )),
        ErrorKind::TooLarge
    );
    assert_eq!(kind(failed("something else")), ErrorKind::Other);
}

#[test]
fn conflict_copies_are_named_beside_the_original() {
    assert_eq!(
        conflict_copy_name("attachments/a b.pdf", "mac", "2026-12-14"),
        "attachments/a b (conflict mac 2026-12-14).pdf"
    );
    assert_eq!(conflict_copy_name("x", "pc", "d"), "x (conflict pc d)");
    assert_eq!(
        conflict_copy_name("maps/Plan.excalidraw.md", "pc", "d"),
        "maps/Plan (conflict pc d).excalidraw.md"
    );
    assert_eq!(
        conflict_copy_name(".excalidraw.md", "pc", "d"),
        ".excalidraw (conflict pc d).md"
    );
}

#[test]
fn markers_need_all_three_lines() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("n.md");
    std::fs::write(&p, "a\n=======\nb\n").unwrap();
    assert!(!has_markers(&p), "a setext heading is not a conflict");
    std::fs::write(&p, "<<<<<<< HEAD\na\n=======\nb\n>>>>>>> origin/main\n").unwrap();
    assert!(has_markers(&p));
}

#[test]
fn the_connections_step_runs_after_the_merge_and_its_commit_is_pushed() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let b = machine(root.path(), "pc", &repo);
    b.write("from-pc.md", "pc\n");
    b.sync();
    let seen = std::cell::Cell::new(false);
    let step = |git: &Git| -> Result<bool, crate::brain::git::GitError> {
        // The other machine's note is already merged in when the step runs.
        seen.set(git.dir.join("from-pc.md").exists());
        std::fs::create_dir_all(git.dir.join("notion")).unwrap();
        std::fs::write(git.dir.join("notion/From Notion.md"), "hi\n").unwrap();
        git.ok(&["add", "-A", "--", "notion"])?;
        git.ok(&["commit", "-q", "-m", "mac: notion t"])?;
        Ok(true)
    };
    let ctx = SyncContext {
        store: &a.store,
        exe: Path::new("/usr/local/bin/haryx"),
        machine: "mac",
        now: "2026-12-15T08:00:00Z",
        connections: Some(&step),
    };
    assert_eq!(sync(&ctx).unwrap(), Outcome::Synced);
    assert!(seen.get());
    assert_eq!(
        remote_file(&repo, "notion/From Notion.md").as_deref(),
        Some("hi")
    );
}

/// A sparse file of `bytes`: the size git status sees, without writing it.
fn sparse(path: &Path, bytes: u64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::File::create(path).unwrap().set_len(bytes).unwrap();
}

#[test]
fn a_file_over_githubs_limit_stays_here_and_the_rest_syncs() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    a.write("Note.md", "hi\n");
    sparse(&a.vault.join("raw/big.bin"), 150_000_000);
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(remote_file(&repo, "Note.md").as_deref(), Some("hi"));
    let tree = Git::at(&a.vault).ok(&["ls-files"]).unwrap();
    assert!(!tree.contains("big.bin"), "{tree}");
    let state = a.store.state();
    assert_eq!(state.error, None);
    assert_eq!(
        state.skipped_files,
        vec![SkippedFile {
            path: "raw/big.bin".into(),
            bytes: 150_000_000,
            reason: crate::brain::config::SkipReason::TooLarge,
        }]
    );

    // Shrunk under the limit, it syncs and is no longer reported.
    std::fs::write(a.vault.join("raw/big.bin"), "small\n").unwrap();
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(remote_file(&repo, "raw/big.bin").as_deref(), Some("small"));
    assert!(a.store.state().skipped_files.is_empty());
}

#[test]
fn a_large_file_of_an_lfs_type_syncs_through_lfs() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    sparse(&a.vault.join("attachments/talk.mov"), 120_000_000);
    assert_eq!(a.sync(), Outcome::Synced);
    assert!(a.store.state().skipped_files.is_empty());
    let tree = Git::at(&a.vault).ok(&["ls-files"]).unwrap();
    assert!(tree.contains("attachments/talk.mov"), "{tree}");
}

/// Commit `path` by hand, as an older HaryX would have, then delete it in a second commit.
fn commit_and_delete(m: &Machine, path: &str, bytes: u64) {
    let git = Git::at(&m.vault);
    sparse(&m.vault.join(path), bytes);
    git.ok(&["add", "-f", path]).unwrap();
    git.ok(&["commit", "-q", "-m", "big"]).unwrap();
    std::fs::remove_file(m.vault.join(path)).unwrap();
    git.ok(&["commit", "-q", "-am", "gone"]).unwrap();
}

fn try_sync(m: &Machine, now: &str) -> crate::Result<Outcome> {
    sync(&SyncContext {
        store: &m.store,
        exe: Path::new("/x"),
        machine: m.name,
        now,
        connections: None,
    })
}

#[test]
fn a_large_file_left_in_unpushed_commits_is_named_and_the_reset_frees_the_vault() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    commit_and_delete(&a, "work été.bin", 120_000_000);
    a.write("Note.md", "hi\n");

    assert!(try_sync(&a, "2026-12-14T09:00:00Z").is_err());
    let error = a.store.state().error.unwrap();
    assert_eq!(error.kind, ErrorKind::TooLarge);
    assert!(
        error.message.contains("work été.bin (120.0 MB)"),
        "{}",
        error.message
    );
    assert_eq!(remote_file(&repo, "Note.md"), None);

    Git::at(&a.vault)
        .ok(&["reset", "-q", "origin/main"])
        .unwrap();
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(remote_file(&repo, "Note.md").as_deref(), Some("hi"));
}

#[cfg(unix)]
#[test]
fn a_push_the_remote_refuses_is_tried_once_and_keeps_its_reason() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    let tries = root.path().join("tries");
    let hook = Path::new(&repo).join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\necho x >> '{}'\necho 'error: GH013: rule violations' >&2\nexit 1\n",
            tries.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    a.write("Note.md", "hi\n");

    assert!(try_sync(&a, "2026-12-14T09:00:00Z").is_err());
    let message = a.store.state().error.unwrap().message;
    assert!(message.contains("GH013"), "{message}");
    assert_eq!(std::fs::read_to_string(tries).unwrap(), "x\n");
}

#[test]
fn repeated_failures_space_out_the_background_sync() {
    let failed = |n: u32| BrainState {
        failed_syncs: n,
        last_failed_at: Some("2026-12-14T09:00:00Z".into()),
        ..BrainState::default()
    };
    assert!(!is_backing_off(&failed(2), "2026-12-14T09:00:01Z"));
    assert!(is_backing_off(&failed(3), "2026-12-14T09:03:59Z"));
    assert!(!is_backing_off(&failed(3), "2026-12-14T09:04:00Z"));
    assert!(is_backing_off(&failed(4), "2026-12-14T09:07:59Z"));
    assert!(is_backing_off(&failed(3000), "2026-12-14T09:14:59Z"));
    assert!(!is_backing_off(&failed(3000), "2026-12-14T09:15:00Z"));
    assert!(!is_backing_off(&failed(3000), "2026-12-14T08:00:00Z"));
    assert!(!is_backing_off(
        &BrainState::default(),
        "2026-12-14T09:00:00Z"
    ));
}

#[test]
fn an_older_vault_learns_to_ignore_files_still_being_written() {
    let root = tempfile::tempdir().unwrap();
    let repo = bare(root.path());
    let a = machine(root.path(), "mac", &repo);
    a.write(".gitignore", "mine/\n");
    a.write("work.partial", "half\n");
    assert_eq!(a.sync(), Outcome::Synced);
    assert_eq!(remote_file(&repo, "work.partial"), None);
    let ignore = remote_file(&repo, ".gitignore").unwrap();
    assert!(
        ignore.starts_with("mine/") && ignore.contains("*.partial"),
        "{ignore}"
    );
}
