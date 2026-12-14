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
    assert_eq!(kind(failed("something else")), ErrorKind::Other);
}

#[test]
fn conflict_copies_are_named_beside_the_original() {
    assert_eq!(
        conflict_copy_name("attachments/a b.pdf", "mac", "2026-12-14"),
        "attachments/a b (conflict mac 2026-12-14).pdf"
    );
    assert_eq!(conflict_copy_name("x", "pc", "d"), "x (conflict pc d)");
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
