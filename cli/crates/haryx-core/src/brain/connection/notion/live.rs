//! A round trip against the real Notion, run by hand only:
//!
//! ```text
//! HARYX_NOTION_LIVE=<root page id> cargo test -p haryx-core notion::live -- --ignored --nocapture
//! ```
//!
//! It reads the saved Notion token (never printed), makes a page "HaryX live test <time>" under
//! the root, syncs a scratch vault with it both ways, checks that nothing in the vault changes
//! on the way back, and trashes the page.

use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::brain::auth::TokenStore;
use crate::brain::connection::engine::{StepContext, step};
use crate::brain::git::Git;
use crate::keychain::Security;
use crate::paths::PathEnv;

const NOTE: &str = "AWS/Certification/HaryX second brain session.md";

/// A note from the session that built this: plain Markdown plus the Obsidian syntax Notion
/// rewrites (a wiki link, emphasis, a highlight-free list, a table, code).
const NOTE_TEXT: &str = "# HaryX second brain session\n\nWhat we did on *2026-12-14* and 2026-12-15:\n\n- Chose the GitHub sign-in and repository in setup.\n- Built the **Notion** connection: the whole vault and a Notion page kept in step.\n- Removed Excalidraw; drawings still keep both copies on a conflict.\n- Fixed sync wiping a setting saved during a sync.\n\nSee [[Welcome]] and [the Notion API](https://developers.notion.com).\n\n| Step | Result |\n| --- | --- |\n| Folder loop | fixed |\n| Markdown | restored |\n\n```rust\nlet x = \"<i>kept</i>\";\n```\n";

fn now() -> String {
    crate::autoswitch::events::now_iso()
}

#[test]
#[ignore = "talks to the real Notion; run by hand"]
fn round_trip_with_a_session_note() {
    let root = std::env::var("HARYX_NOTION_LIVE").expect("HARYX_NOTION_LIVE=<root page id>");
    let env = PathEnv::from_process().unwrap();
    let store_root = crate::paths::store_root_in(&env).unwrap();
    let token = TokenStore::labelled(
        &store_root,
        &env,
        Arc::new(Security::system()),
        crate::brain::connection::NOTION_TOKEN_LABEL,
    )
    .get()
    .expect("no saved Notion token");

    // The test page, under the root the integration can reach.
    let mut setup = NotionRemote::connect(&token, &root, std::env::temp_dir());
    let title = format!("HaryX live test {}", now());
    let page = setup
        .call(
            "POST",
            "/v1/pages",
            Some(json!({
                "parent": {"type": "page_id", "page_id": setup.root.clone()},
                "properties": {"title": {"title": [{"text": {"content": title}}]}},
            })),
        )
        .expect("create the test page");
    let test_root = page["id"].as_str().unwrap().to_owned();
    println!("test page: {title} ({test_root})");

    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(vault.join("AWS/Certification")).unwrap();
    let git = Git::at(&vault);
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "t"],
        &["config", "user.email", "t@t"],
    ] {
        git.ok(args).unwrap();
    }
    std::fs::write(vault.join(NOTE), NOTE_TEXT).unwrap();
    std::fs::write(vault.join("Welcome.md"), "This is your new *vault*.\n").unwrap();
    git.ok(&["add", "-A"]).unwrap();
    git.ok(&["commit", "-q", "-m", "start"]).unwrap();
    Map::new(&test_root, &title, "live")
        .save(&Service::Notion.map_path(&vault))
        .unwrap();

    let result = std::panic::catch_unwind(|| {
        let mut remote = NotionRemote::connect(&token, &test_root, vault.clone());
        for round in 1..=4 {
            let report = step(
                &mut remote,
                &StepContext {
                    git: &git,
                    machine: "live",
                    now: &now(),
                },
            )
            .unwrap();
            println!("round {round}: {report:?}");
            assert!(report.error.is_none(), "{report:?}");
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        let files: Vec<String> = git
            .ok(&["ls-files"])
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with(".haryx/"))
            .map(str::to_owned)
            .collect();
        println!("vault: {files:?}");
        assert_eq!(
            files,
            [
                "AWS/Certification/HaryX second brain session.md",
                "Welcome.md"
            ]
        );
        let back = std::fs::read_to_string(vault.join(NOTE)).unwrap();
        if back != NOTE_TEXT {
            println!("--- sent\n{NOTE_TEXT}--- came back\n{back}---");
        }
        assert_eq!(
            back, NOTE_TEXT,
            "the note changed on its way through Notion"
        );
        assert_eq!(
            std::fs::read_to_string(vault.join("Welcome.md")).unwrap(),
            "This is your new *vault*.\n"
        );

        // A second, empty vault connecting to the same page: everything comes back from Notion.
        let other = dir.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let og = Git::at(&other);
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "t"],
            &["config", "user.email", "t@t"],
        ] {
            og.ok(args).unwrap();
        }
        Map::new(&test_root, &title, "live2")
            .save(&Service::Notion.map_path(&other))
            .unwrap();
        let mut remote = NotionRemote::connect(&token, &test_root, other.clone());
        for round in 1..=3 {
            let report = step(
                &mut remote,
                &StepContext {
                    git: &og,
                    machine: "live2",
                    now: &now(),
                },
            )
            .unwrap();
            println!("other vault, round {round}: {report:?}");
            assert!(report.error.is_none(), "{report:?}");
        }
        let files: Vec<String> = og
            .ok(&["ls-files"])
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with(".haryx/"))
            .map(str::to_owned)
            .collect();
        println!("other vault: {files:?}");
        for f in &files {
            if f.ends_with("AWS.md") {
                println!(
                    "--- {f} from Notion:\n{:?}",
                    std::fs::read_to_string(other.join(f)).unwrap()
                );
            }
        }
        for f in [
            "AWS/Certification/HaryX second brain session.md",
            "Welcome.md",
        ] {
            let back = std::fs::read_to_string(other.join(f)).unwrap_or_default();
            let sent = std::fs::read_to_string(vault.join(f)).unwrap();
            if back != sent {
                println!("--- {f} sent\n{sent}--- came back\n{back}---");
            }
        }
        assert_eq!(
            files,
            [
                "AWS/Certification/HaryX second brain session.md",
                "Welcome.md"
            ]
        );
        // A machine that never had the note gets Notion's form: the title heading is the page
        // title (and the file name), fences use Notion's short names.
        let expected = NOTE_TEXT
            .strip_prefix("# HaryX second brain session\n\n")
            .unwrap()
            .replace("```rust", "```rs");
        assert_eq!(std::fs::read_to_string(other.join(NOTE)).unwrap(), expected);

        // An edit in the second vault reaches Notion, and the first vault gets it.
        let edited = format!("{expected}\nAdded on the second machine: [[Welcome]] still links.\n");
        std::fs::write(other.join(NOTE), &edited).unwrap();
        og.ok(&["commit", "-qam", "edit"]).unwrap();
        let run = |g: &Git, v: &std::path::Path, m: &str| {
            let mut r = NotionRemote::connect(&token, &test_root, v.to_path_buf());
            let report = step(
                &mut r,
                &StepContext {
                    git: g,
                    machine: m,
                    now: &now(),
                },
            )
            .unwrap();
            println!("{m}: {report:?}");
            assert!(report.error.is_none(), "{report:?}");
        };
        run(&og, &other, "live2");
        std::thread::sleep(std::time::Duration::from_secs(3));
        // The first vault's map cursor may be ahead of search's index: force a full scan.
        let mut map = Map::load(&Service::Notion.map_path(&vault)).unwrap();
        map.checked_at = None;
        map.scanned_at = None;
        map.save(&Service::Notion.map_path(&vault)).unwrap();
        run(&git, &vault, "live");
        let first = std::fs::read_to_string(vault.join(NOTE)).unwrap();
        println!("--- first vault now:\n{first}---");
        assert!(first.contains("Added on the second machine: [[Welcome]] still links."));
        assert!(
            first.starts_with("# HaryX second brain session"),
            "kept its heading"
        );
        run(&git, &vault, "live");
        run(&og, &other, "live2");
        assert_eq!(
            std::fs::read_to_string(vault.join(NOTE)).unwrap(),
            first,
            "settled"
        );
    });
    let _ = setup.call(
        "PATCH",
        &format!("/v1/pages/{test_root}"),
        Some(json!({"in_trash": true})),
    );
    println!("test page trashed");
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
#[ignore = "talks to the real Notion; run by hand"]
fn list_the_root() {
    let root = std::env::var("HARYX_NOTION_LIVE").expect("HARYX_NOTION_LIVE=<root page id>");
    let env = PathEnv::from_process().unwrap();
    let token = TokenStore::labelled(
        &crate::paths::store_root_in(&env).unwrap(),
        &env,
        Arc::new(Security::system()),
        crate::brain::connection::NOTION_TOKEN_LABEL,
    )
    .get()
    .expect("no saved Notion token");
    let mut r = NotionRemote::connect(&token, &root, std::env::temp_dir());
    for item in r.walk().unwrap() {
        println!(
            "{:?} {} {:?} (parent {})",
            item.kind, item.id, item.title, item.parent
        );
    }
}

#[test]
#[ignore = "talks to the real Notion; run by hand"]
fn trash_pages() {
    let ids = std::env::var("HARYX_NOTION_TRASH").expect("HARYX_NOTION_TRASH=<id,id,…>");
    let env = PathEnv::from_process().unwrap();
    let token = TokenStore::labelled(
        &crate::paths::store_root_in(&env).unwrap(),
        &env,
        Arc::new(Security::system()),
        crate::brain::connection::NOTION_TOKEN_LABEL,
    )
    .get()
    .expect("no saved Notion token");
    let mut r = NotionRemote::connect(&token, "x", std::env::temp_dir());
    for id in ids.split(',') {
        r.call(
            "PATCH",
            &format!("/v1/pages/{id}"),
            Some(json!({"in_trash": true})),
        )
        .unwrap();
        println!("trashed {id}");
    }
}

/// Copies of real notes (`HARYX_NOTION_LIVE_FROM=<vault>`, its `AWS/` folder) through Notion and
/// back, with waits long enough for Notion to reformat what it stored.
#[test]
#[ignore = "talks to the real Notion; run by hand"]
fn real_notes_stay_unchanged() {
    let root = std::env::var("HARYX_NOTION_LIVE").expect("HARYX_NOTION_LIVE=<root page id>");
    let from = std::path::PathBuf::from(std::env::var("HARYX_NOTION_LIVE_FROM").unwrap());
    let env = PathEnv::from_process().unwrap();
    let token = TokenStore::labelled(
        &crate::paths::store_root_in(&env).unwrap(),
        &env,
        Arc::new(Security::system()),
        crate::brain::connection::NOTION_TOKEN_LABEL,
    )
    .get()
    .expect("no saved Notion token");
    let mut setup = NotionRemote::connect(&token, &root, std::env::temp_dir());
    let title = format!("HaryX live test {}", now());
    let page = setup
        .call(
            "POST",
            "/v1/pages",
            Some(json!({
                "parent": {"type": "page_id", "page_id": setup.root.clone()},
                "properties": {"title": {"title": [{"text": {"content": title}}]}},
            })),
        )
        .unwrap();
    let test_root = page["id"].as_str().unwrap().to_owned();
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    let git = Git::at(&vault);
    std::fs::create_dir_all(&vault).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "t"],
        &["config", "user.email", "t@t"],
    ] {
        git.ok(args).unwrap();
    }
    let status = std::process::Command::new("cp")
        .args(["-R"])
        .arg(from.join("AWS"))
        .arg(&vault)
        .status()
        .unwrap();
    assert!(status.success());
    git.ok(&["add", "-A"]).unwrap();
    git.ok(&["commit", "-q", "-m", "start"]).unwrap();
    let start = git.ok(&["rev-parse", "HEAD"]).unwrap();
    Map::new(&test_root, &title, "live")
        .save(&Service::Notion.map_path(&vault))
        .unwrap();
    let result = std::panic::catch_unwind(|| {
        let mut remote = NotionRemote::connect(&token, &test_root, vault.clone());
        for round in 1..=5 {
            if round > 2 {
                // Notion reformats a page some time after it is written; force a full read.
                std::thread::sleep(std::time::Duration::from_secs(30));
                let mut map = Map::load(&Service::Notion.map_path(&vault)).unwrap();
                map.checked_at = None;
                map.scanned_at = None;
                map.save(&Service::Notion.map_path(&vault)).unwrap();
            }
            let report = step(
                &mut remote,
                &StepContext {
                    git: &git,
                    machine: "live",
                    now: &now(),
                },
            )
            .unwrap();
            println!("round {round}: {report:?}");
            assert!(report.error.is_none(), "{report:?}");
        }
        let diff = git
            .ok(&[
                "diff",
                "--stat",
                start.trim(),
                "HEAD",
                "--",
                ".",
                ":!.haryx",
            ])
            .unwrap();
        let full = git
            .ok(&["diff", start.trim(), "HEAD", "--", ".", ":!.haryx"])
            .unwrap();
        assert!(diff.trim().is_empty(), "notes changed:\n{full}");
    });
    let _ = setup.call(
        "PATCH",
        &format!("/v1/pages/{test_root}"),
        Some(json!({"in_trash": true})),
    );
    println!("test page trashed");
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}
