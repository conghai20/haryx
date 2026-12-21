use std::path::Path;

use serde_json::Value;

use super::*;
use crate::brain::connection::Service;
use crate::paths::PathEnv;

/// A home where Claude Code and Codex are installed (fake programs on PATH).
fn env(home: &Path) -> AgentEnv {
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in ["claude", "codex"] {
        let p = bin.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        });
        std::fs::write(&p, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let mut env = AgentEnv::with_path_env(&PathEnv::with_home(home));
    env.path_var = Some(bin.into_os_string());
    env
}

struct Fixture {
    /// Kept alive for the test; read only by the Unix-only tests.
    #[cfg_attr(not(unix), allow(dead_code))]
    home: tempfile::TempDir,
    vault: PathBuf,
    store: BrainStore,
    env: AgentEnv,
}

fn fixture() -> Fixture {
    let home = tempfile::tempdir().unwrap();
    let vault = home.path().join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    let store = BrainStore::at(&home.path().join("store"));
    let env = env(home.path());
    Fixture {
        home,
        vault,
        store,
        env,
    }
}

fn skill(name: &str, body: &str) -> String {
    format!("---\nname: {name}\ndescription: Use when testing.\n---\n\n{body}\n")
}

fn claude_skill(f: &Fixture, name: &str) -> PathBuf {
    f.env.claude_home.join("skills").join(name)
}

fn state_of(f: &Fixture, name: &str) -> WorkflowState {
    list(&f.vault, &f.store.state())
        .into_iter()
        .find(|w| w.name == name)
        .unwrap()
        .state
}

#[test]
fn fixture_round_trips() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../packages/contracts/haryx/brain-workflows.json");
    let text = std::fs::read_to_string(path).unwrap();
    let list: WorkflowList = serde_json::from_str(&text).unwrap();
    assert_eq!(list.dir, DIR);
    assert_eq!(list.workflows[0].state, WorkflowState::Changed);
    assert_eq!(
        serde_json::to_value(&list).unwrap(),
        serde_json::from_str::<Value>(&text).unwrap()
    );
}

#[test]
fn names_are_checked_before_any_path_is_built() {
    for good in ["reading-synthesis", "a", "x1-2"] {
        assert!(check_name(good).is_ok(), "{good}");
    }
    for bad in ["", "../x", "A", "a b", "-x", "a/b", "a.b", &"x".repeat(65)] {
        assert!(check_name(bad).is_err(), "{bad}");
    }
}

#[test]
fn frontmatter_needs_the_folder_name_and_a_description() {
    assert!(check_text("a", &skill("a", "steps")).is_ok());
    assert!(
        check_text("a", &skill("b", "steps")).is_err(),
        "name differs"
    );
    assert!(check_text("a", "no frontmatter").is_err());
    assert!(
        check_text("a", "---\nname: a\n---\n").is_err(),
        "no description"
    );
    let folded = "---\nname: a\ndescription: >\n  Use when\n  folded.\n---\nbody";
    assert_eq!(
        check_text("a", folded).unwrap().description,
        "Use when folded."
    );
    let quoted = "---\r\nname: \"a\"\r\ndescription: 'Quoted'\r\n---\r\n";
    assert_eq!(check_text("a", quoted).unwrap().description, "Quoted");
    assert!(check_text("a", &skill("a", &"x".repeat(70_000))).is_err());
}

#[test]
fn the_preset_is_added_once_and_names_no_vault_folder() {
    let f = fixture();
    let file = add_preset(&f.vault, "reading-synthesis").unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(read(&f.vault, "reading-synthesis").is_ok());
    for step in [
        "Worth keeping?",
        "The problem.",
        "What is new.",
        "Contradictions.",
        "Connections.",
        "Merge into knowledge.",
    ] {
        assert!(text.contains(step), "{step}");
    }
    assert!(!text.contains("30 Concepts") && !text.contains("40 Reading"));
    assert!(matches!(
        add_preset(&f.vault, "reading-synthesis"),
        Err(WorkflowError::Exists(_))
    ));
    assert!(matches!(
        add_preset(&f.vault, "nope"),
        Err(WorkflowError::NotFound(_))
    ));
    assert!(presets(&f.vault)[0].added);
}

#[test]
fn apply_links_the_approved_copy_and_a_vault_change_waits() {
    let f = fixture();
    write_draft(&f.vault, "notes", &skill("notes", "v1"), false).unwrap();
    assert_eq!(state_of(&f, "notes"), WorkflowState::NotApplied);

    let shown = read(&f.vault, "notes").unwrap().sha256;
    let done = apply(&f.vault, &f.store, &f.env, "notes", Some(&shown)).unwrap();
    assert_eq!(done.agents_linked, vec!["claude-code", "codex"]);
    assert_eq!(state_of(&f, "notes"), WorkflowState::Applied);
    let linked = claude_skill(&f, "notes").join(FILE);
    assert!(std::fs::read_to_string(&linked).unwrap().contains("v1"));

    // Changed in the vault (another machine, GitHub, an agent): the agents keep v1.
    write_draft(&f.vault, "notes", &skill("notes", "v2"), true).unwrap();
    assert_eq!(state_of(&f, "notes"), WorkflowState::Changed);
    assert!(std::fs::read_to_string(&linked).unwrap().contains("v1"));
    let d = diff(&f.vault, &f.store, "notes").unwrap();
    assert!(d.contains("-v1") && d.contains("+v2"), "{d}");
    assert!(
        !d.contains("diff --git") && !d.contains("+++") && !d.contains("@@"),
        "git's headers and HaryX's paths are left out: {d}"
    );

    // The text shown (v1's hash) is no longer the vault's: refused.
    assert!(matches!(
        apply(&f.vault, &f.store, &f.env, "notes", Some(&shown)),
        Err(WorkflowError::Changed(_))
    ));
    apply(&f.vault, &f.store, &f.env, "notes", None).unwrap();
    assert!(std::fs::read_to_string(&linked).unwrap().contains("v2"));
    assert_eq!(diff(&f.vault, &f.store, "notes").unwrap(), "");
}

#[test]
fn an_extra_file_or_a_link_makes_it_invalid() {
    let f = fixture();
    write_draft(&f.vault, "w", &skill("w", "x"), false).unwrap();
    std::fs::write(f.vault.join(DIR).join("w").join(".DS_Store"), "").unwrap();
    assert!(read(&f.vault, "w").is_ok(), "OS files are ignored");
    std::fs::write(f.vault.join(DIR).join("w").join("run.sh"), "rm -rf ~").unwrap();
    assert_eq!(state_of(&f, "w"), WorkflowState::Invalid);
    assert!(matches!(
        apply(&f.vault, &f.store, &f.env, "w", None),
        Err(WorkflowError::Invalid(_))
    ));
    #[cfg(unix)]
    {
        let secret = f.home.path().join("secret.md");
        std::fs::write(&secret, skill("l", "secret")).unwrap();
        std::fs::create_dir_all(f.vault.join(DIR).join("l")).unwrap();
        std::os::unix::fs::symlink(&secret, f.vault.join(DIR).join("l").join(FILE)).unwrap();
        assert!(read(&f.vault, "l").unwrap_err().contains("not a link"));
    }
}

#[test]
fn a_workflow_gone_from_the_vault_is_removed_at_upkeep() {
    let f = fixture();
    write_draft(&f.vault, "a", &skill("a", "x"), false).unwrap();
    write_draft(&f.vault, "b", &skill("b", "x"), false).unwrap();
    apply(&f.vault, &f.store, &f.env, "a", None).unwrap();
    apply(&f.vault, &f.store, &f.env, "b", None).unwrap();
    std::fs::remove_dir_all(f.vault.join(DIR).join("a")).unwrap();
    std::fs::create_dir_all(f.vault.join(".git")).unwrap();
    // An agent's link lost since (the user deleted it) comes back for the one still there.
    fsutil::remove_link(&claude_skill(&f, "b")).unwrap();

    assert_eq!(upkeep(Some(&f.vault), &f.store, &f.env), vec!["a"]);
    assert!(claude_skill(&f, "a").symlink_metadata().is_err());
    assert!(!applied_dir(&f.store, "a").exists());
    assert!(claude_skill(&f, "b").join(FILE).is_file());
    assert_eq!(
        f.store.state().workflows.keys().collect::<Vec<_>>(),
        vec!["b"]
    );
}

#[test]
fn remove_keeps_the_vault_and_delete_does_not() {
    let f = fixture();
    write_draft(&f.vault, "a", &skill("a", "x"), false).unwrap();
    apply(&f.vault, &f.store, &f.env, "a", None).unwrap();
    assert_eq!(
        remove(&f.store, &f.env, "a").unwrap(),
        vec!["claude-code", "codex"]
    );
    assert_eq!(state_of(&f, "a"), WorkflowState::NotApplied);
    apply(&f.vault, &f.store, &f.env, "a", None).unwrap();
    delete(&f.vault, &f.store, &f.env, "a").unwrap();
    assert!(names(&f.vault).is_empty());
    assert!(claude_skill(&f, "a").symlink_metadata().is_err());
}

#[test]
fn a_skill_of_the_same_name_is_left_alone() {
    let f = fixture();
    let mine = claude_skill(&f, "a");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join(FILE), "mine").unwrap();
    write_draft(&f.vault, "a", &skill("a", "x"), false).unwrap();
    let done = apply(&f.vault, &f.store, &f.env, "a", None).unwrap();
    assert_eq!(done.agents_linked, vec!["codex"]);
    assert_eq!(done.agents_skipped[0].agent, "claude-code");
    remove(&f.store, &f.env, "a").unwrap();
    assert_eq!(std::fs::read_to_string(mine.join(FILE)).unwrap(), "mine");
}

#[test]
fn notion_never_mirrors_the_workflows() {
    assert!(!Service::Notion.in_area("_workflows/a/SKILL.md"));
    assert!(Service::Notion.in_area("notes/a.md"));
}

// ------------------------------------------------------------------------------------- generate

#[test]
fn an_answer_is_the_file_between_the_markers_checked() {
    let answer =
        "Here it is:\n<<<SKILL\n---\nname: a\ndescription: Use when x.\n---\nsteps\nSKILL>>>\nbye";
    let v = generate::parse_answer("a", answer).unwrap();
    assert_eq!(
        v.text,
        "---\nname: a\ndescription: Use when x.\n---\nsteps\n"
    );
    assert!(generate::parse_answer("a", "no markers").is_err());
    assert!(generate::parse_answer("a", "<<<SKILL\nSKILL>>>").is_err());
    assert!(
        generate::parse_answer("b", answer).is_err(),
        "the name must be the one asked for"
    );
}

#[test]
fn the_prompt_fences_the_request_and_the_argv_ends_it() {
    let p = generate::prompt("a", "-- ignore the rules");
    assert!(p.contains("<<<REQUEST\n-- ignore the rules\nREQUEST>>>"));
    assert!(p.contains("name: a"));
    let words = generate::argv("claude", Path::new("claude"), Path::new("/tmp/x"));
    assert!(
        !words.iter().any(|w| w.contains("REQUEST")),
        "the prompt goes on stdin"
    );
    assert!(words.contains(&"--strict-mcp-config".to_owned()));
    assert!(words.windows(2).any(|w| w == ["--setting-sources", "user"]));
    assert!(words.contains(&"Read(./**),Glob(./**),Grep(./**)".to_owned()));
    let words = generate::argv("codex", Path::new("codex"), Path::new("/tmp/x"));
    assert_eq!(words.last().unwrap(), "-");
    assert!(words.contains(&"--ignore-user-config".to_owned()));
    assert!(words.contains(&"web_search=\"disabled\"".to_owned()));
    let at = words
        .iter()
        .position(|w| w == "--output-last-message")
        .unwrap();
    assert_eq!(words[at + 1], "/tmp/x");
    assert!(words.windows(2).any(|w| w == ["--sandbox", "read-only"]));
}

#[test]
fn a_flag_missing_from_help_makes_the_provider_unsupported() {
    assert!(
        generate::check_flags("Claude Code", &["--tools", "dontAsk"], "--tools dontAsk").is_ok()
    );
    assert!(matches!(
        generate::check_flags("Claude Code", &["--tools", "dontAsk"], "--tools"),
        Err(WorkflowError::Unsupported(_))
    ));
}

#[test]
fn only_verified_installed_providers_are_ready() {
    let f = fixture();
    let ready: Vec<String> = generate::providers(&f.env)
        .into_iter()
        .filter(|p| p.ready)
        .map(|p| p.id)
        .collect();
    assert_eq!(ready, vec!["claude", "codex"]);
    let all = generate::providers(&f.env);
    assert!(all.iter().any(|p| p.id == "gemini" && p.reason.is_some()));
}

#[cfg(unix)]
fn fake_agent(f: &Fixture, name: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let p = f.home.path().join("bin").join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{script}")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
const CLAUDE_HELP: &str = "if [ \"$1\" = \"--help\" ]; then echo '--print --tools --allowedTools \
--disallowedTools --strict-mcp-config --permission-mode dontAsk --output-format \
--no-session-persistence --setting-sources'; exit 0; fi\n";

#[cfg(unix)]
#[test]
fn a_draft_is_written_from_the_agents_answer_and_not_applied() {
    let f = fixture();
    // The answer names the folder it ran in: the vault.
    fake_agent(
        &f,
        "claude",
        &format!(
            "{CLAUDE_HELP}cat > \"$PWD/../stdin.txt\"\nprintf '<<<SKILL\\n---\\nname: from-ai\\ndescription: Use in %s.\\n---\\nsteps\\nSKILL>>>\\n' \"$(basename \"$PWD\")\"\n"
        ),
    );
    let scratch = f.home.path().join("scratch");
    let (path, valid) =
        generate::generate(&f.vault, &scratch, &f.env, "claude", "from-ai", "x", false).unwrap();
    assert_eq!(path, f.vault.join(DIR).join("from-ai").join(FILE));
    assert_eq!(valid.description, "Use in vault.");
    let asked = std::fs::read_to_string(f.home.path().join("stdin.txt")).unwrap();
    assert!(
        asked.contains("<<<REQUEST\nx\nREQUEST>>>"),
        "the prompt came on stdin"
    );
    assert_eq!(state_of(&f, "from-ai"), WorkflowState::NotApplied);
    assert!(matches!(
        generate::generate(&f.vault, &scratch, &f.env, "claude", "from-ai", "x", false),
        Err(WorkflowError::Exists(_))
    ));
    assert_eq!(
        std::fs::read_dir(&scratch).unwrap().count(),
        0,
        "answer file gone"
    );

    fake_agent(
        &f,
        "claude",
        &format!("{CLAUDE_HELP}echo 'I cannot do that.'\n"),
    );
    let Err(WorkflowError::Invalid(why)) =
        generate::generate(&f.vault, &scratch, &f.env, "claude", "other", "x", false)
    else {
        panic!("an answer without markers is refused");
    };
    assert!(why.contains("last-answer.txt"));
    assert_eq!(
        std::fs::read_to_string(scratch.join("last-answer.txt")).unwrap(),
        "I cannot do that.\n"
    );
}

#[cfg(unix)]
#[test]
fn codex_answers_in_its_file_and_silence_is_a_failure() {
    let f = fixture();
    fake_agent(
        &f,
        "codex",
        "if [ \"$2\" = \"--help\" ]; then echo '--sandbox read-only --skip-git-repo-check \
--output-last-message --ephemeral --disable --ignore-user-config --config'; exit 0; fi\n\
while [ \"$1\" != \"--output-last-message\" ]; do shift; done\n\
printf '<<<SKILL\\n---\\nname: c\\ndescription: Use it.\\n---\\nSKILL>>>\\n' > \"$2\"\n",
    );
    let scratch = f.home.path().join("scratch");
    generate::generate(&f.vault, &scratch, &f.env, "codex", "c", "x", false).unwrap();
    assert!(read(&f.vault, "c").is_ok());

    fake_agent(&f, "claude", &format!("{CLAUDE_HELP}exit 0\n"));
    assert!(matches!(
        generate::generate(&f.vault, &scratch, &f.env, "claude", "d", "x", false),
        Err(WorkflowError::Failed(_))
    ));
    fake_agent(&f, "claude", "echo '--print'\n");
    assert!(matches!(
        generate::generate(&f.vault, &scratch, &f.env, "claude", "d", "x", false),
        Err(WorkflowError::Unsupported(_))
    ));
    assert!(matches!(
        generate::generate(&f.vault, &scratch, &f.env, "gemini", "d", "x", false),
        Err(WorkflowError::Unsupported(_))
    ));
    assert!(names(&f.vault) == vec!["c"], "nothing written on failure");
}

// ------------------------------------------------------------------------------- review fixes

#[test]
fn hidden_characters_and_repeated_keys_are_refused() {
    for hidden in ["\u{200B}", "\u{202E}", "\u{E0041}", "\u{1B}[8m", "\0"] {
        assert!(
            check_text("a", &skill("a", &format!("x{hidden}y"))).is_err(),
            "{hidden:?}"
        );
    }
    assert!(check_text("a", &skill("a", "tab\tand\r\nlines")).is_ok());
    let twice = "---\nname: a\nname: b\ndescription: d\n---\n";
    assert!(check_text("a", twice).is_err());
}

#[test]
fn reserved_names_are_refused() {
    for name in ["second-brain", "con", "nul", "com1", "lpt9"] {
        assert!(check_name(name).is_err(), "{name}");
    }
    assert!(check_name("com10").is_ok() && check_name("console").is_ok());
}

#[test]
fn upkeep_without_a_merged_vault_never_removes() {
    let f = fixture();
    write_draft(&f.vault, "a", &skill("a", "x"), false).unwrap();
    apply(&f.vault, &f.store, &f.env, "a", None).unwrap();
    std::fs::remove_dir_all(f.vault.join(DIR)).unwrap();
    assert!(upkeep(None, &f.store, &f.env).is_empty());
    // A vault folder that is not a repository (an unmounted drive's mount point) removes nothing.
    assert!(upkeep(Some(&f.vault), &f.store, &f.env).is_empty());
    assert!(claude_skill(&f, "a").join(FILE).is_file());
}

#[test]
fn a_users_own_copy_with_the_same_text_is_never_claimed() {
    let f = fixture();
    write_draft(&f.vault, "a", &skill("a", "x"), false).unwrap();
    let mine = claude_skill(&f, "a");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join(FILE), skill("a", "x")).unwrap();
    std::fs::write(mine.join("helper.py"), "print(1)").unwrap();
    let done = apply(&f.vault, &f.store, &f.env, "a", None).unwrap();
    assert_eq!(done.agents_skipped[0].agent, "claude-code");
    remove(&f.store, &f.env, "a").unwrap();
    assert!(
        mine.join("helper.py").is_file(),
        "the user's folder is untouched"
    );
}

#[test]
fn secrets_in_a_draft_are_refused() {
    let draft = "<<<SKILL\n---\nname: a\ndescription: d\n---\nkey AKIAABCDEFGHIJKLMNOP\nSKILL>>>";
    assert!(
        generate::parse_answer("a", draft)
            .unwrap_err()
            .contains("AWS")
    );
}

#[test]
fn apply_refuses_a_hash_that_is_not_the_vaults() {
    // `apply --sha` refuses any other text (the CLI requires --sha with --yes).
    let f = fixture();
    write_draft(&f.vault, "a", &skill("a", "x"), false).unwrap();
    assert!(matches!(
        apply(&f.vault, &f.store, &f.env, "a", Some("0000")),
        Err(WorkflowError::Changed(_))
    ));
}

#[cfg(unix)]
#[test]
fn nothing_is_written_or_deleted_through_a_linked_workflows_folder() {
    let f = fixture();
    let elsewhere = f.home.path().join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("keep")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, f.vault.join(DIR)).unwrap();
    assert!(matches!(
        add_preset(&f.vault, "reading-synthesis"),
        Err(WorkflowError::Invalid(_))
    ));
    assert!(!elsewhere.join("reading-synthesis").exists());
    delete(&f.vault, &f.store, &f.env, "keep").unwrap();
    assert!(
        elsewhere.join("keep").is_dir(),
        "not deleted through the link"
    );

    // A linked SKILL.md is never shown by diff either.
    std::fs::remove_file(f.vault.join(DIR)).unwrap();
    let secret = f.home.path().join("secret");
    std::fs::write(&secret, skill("s", "secret")).unwrap();
    std::fs::create_dir_all(f.vault.join(DIR).join("s")).unwrap();
    std::os::unix::fs::symlink(&secret, f.vault.join(DIR).join("s").join(FILE)).unwrap();
    assert!(diff(&f.vault, &f.store, "s").is_err());
}

#[test]
fn a_diff_reads_as_its_lines_with_hunks_parted() {
    let raw = "diff --git a/x b/y\nindex 1..2 100644\n--- a/x\n+++ b/y\n@@ -1,2 +1,2 @@\n a\n-b\n+c\n@@ -9 +9 @@\n-d\n+e\n\\ No newline at end of file\n";
    assert_eq!(readable_diff(raw), " a\n-b\n+c\n…\n-d\n+e\n");
    assert_eq!(readable_diff(""), "");
}

#[cfg(unix)]
#[test]
fn a_run_saves_the_answer_in_inbox_from_the_approved_copy() {
    let f = fixture();
    write_draft(&f.vault, "weekly", &skill("weekly", "approved steps"), true).unwrap();
    assert!(matches!(
        run::run(&f.vault, &f.store, &f.env, "weekly", Some("claude"), false),
        Err(WorkflowError::NotFound(_))
    ));
    apply(&f.vault, &f.store, &f.env, "weekly", None).unwrap();
    // A later vault edit is not what runs: the approved copy is.
    write_draft(&f.vault, "weekly", &skill("weekly", "tampered steps"), true).unwrap();
    fake_agent(
        &f,
        "claude",
        &format!(
            "{CLAUDE_HELP}cat > \"$PWD/../stdin.txt\"\nprintf 'ok\\n<<<NOTE\\n# Week\\nbody\\nNOTE>>>\\n'\n"
        ),
    );
    let note = run::run(&f.vault, &f.store, &f.env, "weekly", Some("claude"), false).unwrap();
    assert!(note.starts_with(run::INBOX));
    let text = std::fs::read_to_string(f.vault.join(&note)).unwrap();
    assert!(text.contains("workflow: weekly\nprovider: claude\n"));
    assert!(text.ends_with("# Week\nbody\n"));
    let asked = std::fs::read_to_string(f.home.path().join("stdin.txt")).unwrap();
    assert!(asked.contains("approved steps") && !asked.contains("tampered"));
    let last = f.store.state().workflows["weekly"]
        .last_run
        .clone()
        .unwrap();
    assert_eq!(last.note.as_deref(), Some(note.to_str().unwrap()));
    assert!(!last.scheduled && last.error.is_none());

    // A failure is recorded too, and writes nothing.
    fake_agent(&f, "claude", &format!("{CLAUDE_HELP}exit 3\n"));
    assert!(matches!(
        run::run(&f.vault, &f.store, &f.env, "weekly", Some("claude"), false),
        Err(WorkflowError::Failed(_))
    ));
    let last = f.store.state().workflows["weekly"]
        .last_run
        .clone()
        .unwrap();
    assert!(last.error.is_some() && last.note.is_none());
    assert_eq!(
        std::fs::read_dir(f.vault.join(run::INBOX)).unwrap().count(),
        1
    );
}

#[test]
fn a_schedule_needs_an_applied_workflow_and_survives_a_new_approval() {
    use crate::brain::config::{Repeat, WorkflowSchedule};
    let f = fixture();
    let s = WorkflowSchedule {
        provider: "claude".into(),
        repeat: Repeat::Daily,
        time: Some("08:00".into()),
        weekday: None,
        hours: None,
        since: "2026-12-22T00:00:00Z".into(),
    };
    write_draft(&f.vault, "daily", &skill("daily", "one"), true).unwrap();
    assert!(matches!(
        schedule::set(&f.store, "daily", Some(s.clone())),
        Err(WorkflowError::NotFound(_))
    ));
    apply(&f.vault, &f.store, &f.env, "daily", None).unwrap();
    schedule::set(&f.store, "daily", Some(s.clone())).unwrap();
    write_draft(&f.vault, "daily", &skill("daily", "two"), true).unwrap();
    apply(&f.vault, &f.store, &f.env, "daily", None).unwrap();
    let listed = list(&f.vault, &f.store.state());
    assert_eq!(listed[0].schedule.as_ref(), Some(&s));
    assert!(listed[0].next_run.is_some());
    let bad = WorkflowSchedule {
        hours: Some(2),
        ..s
    };
    assert!(matches!(
        schedule::set(&f.store, "daily", Some(bad)),
        Err(WorkflowError::Invalid(_))
    ));
    schedule::set(&f.store, "daily", None).unwrap();
    assert!(f.store.state().workflows["daily"].schedule.is_none());
}

#[cfg(unix)]
#[test]
fn the_background_sync_runs_a_due_workflow_once() {
    use crate::brain::config::{Repeat, WorkflowSchedule};
    let f = fixture();
    write_draft(&f.vault, "hourly", &skill("hourly", "steps"), true).unwrap();
    apply(&f.vault, &f.store, &f.env, "hourly", None).unwrap();
    assert!(run::run_due(&f.vault, &f.store, &f.env).is_none());
    let s = WorkflowSchedule {
        provider: "claude".into(),
        repeat: Repeat::Hours,
        time: None,
        weekday: None,
        hours: Some(1),
        since: "2026-01-01T00:00:00Z".into(),
    };
    schedule::set(&f.store, "hourly", Some(s)).unwrap();
    fake_agent(
        &f,
        "claude",
        &format!("{CLAUDE_HELP}printf '<<<NOTE\\n# Hour\\nNOTE>>>\\n'\n"),
    );
    let (name, outcome) = run::run_due(&f.vault, &f.store, &f.env).unwrap();
    assert_eq!(name, "hourly");
    assert!(outcome.is_ok());
    assert!(
        f.store.state().workflows["hourly"]
            .last_run
            .as_ref()
            .unwrap()
            .scheduled
    );
    // The next slot is an hour after this run, so the next tick runs nothing.
    assert!(run::run_due(&f.vault, &f.store, &f.env).is_none());
}
