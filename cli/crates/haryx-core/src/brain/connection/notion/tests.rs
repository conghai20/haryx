//! The Notion remote against a fake Notion that answers the documented requests from memory.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;
use crate::brain::connection::engine::{StepContext, step};
use crate::brain::connection::transport::{CallError, Refusal};
use crate::brain::git::Git;

const ROOT: &str = "11111111-1111-1111-1111-111111111111";
const DS: &str = "dddddddd-dddd-dddd-dddd-dddddddddddd";

#[derive(Default)]
struct FakeNotion {
    /// id → page object (with `markdown` kept beside it).
    pages: BTreeMap<String, Value>,
    clock: u32,
    calls: Vec<String>,
    downloads: Vec<String>,
}

fn id(n: u32) -> String {
    format!("{n:08x}-0000-0000-0000-000000000000")
}

impl FakeNotion {
    fn tick(&mut self) -> String {
        self.clock += 1;
        format!("2026-12-14T09:{:02}:00.000Z", self.clock)
    }

    fn page(&mut self, n: u32, parent: Value, title: &str, markdown: &str) -> String {
        let id = id(n);
        let edited = self.tick();
        let mut properties = json!({"title": {"type": "title", "title": [{"plain_text": title}]}});
        if parent["type"] == "data_source_id" {
            properties = json!({
                "Name": {"type": "title", "title": [{"plain_text": title}]},
                "Pages": {"type": "number", "number": 412},
            });
        }
        self.pages.insert(
            id.clone(),
            json!({"object": "page", "id": id, "parent": parent, "properties": properties,
                   "last_edited_time": edited, "in_trash": false, "markdown": markdown}),
        );
        id
    }

    fn refused(status: u16, code: &str) -> CallError {
        CallError::Refused(Refusal {
            status,
            code: code.into(),
            message: code.into(),
        })
    }

    fn touch(&mut self, id: &str) {
        let edited = self.tick();
        self.pages.get_mut(id).unwrap()["last_edited_time"] = Value::from(edited);
    }
}

impl Transport for FakeNotion {
    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, CallError> {
        self.calls.push(format!("{method} {path}"));
        let parts: Vec<&str> = path.split('?').next().unwrap().split('/').collect();
        match (method, &parts[2..]) {
            ("POST", ["search"]) => {
                let object = body.unwrap()["filter"]["value"].as_str().unwrap();
                let mut results: Vec<Value> = if object == "data_source" {
                    vec![
                        json!({"object": "data_source", "id": DS, "title": [{"plain_text": "Books"}],
                        "parent": {"type": "database_id", "database_id": "x"},
                        "database_parent": {"type": "page_id", "page_id": ROOT},
                        "last_edited_time": "2026-12-14T08:00:00.000Z"}),
                    ]
                } else {
                    self.pages
                        .values()
                        .filter(|p| p["id"] != ROOT)
                        .cloned()
                        .collect()
                };
                results.sort_by(|a, b| {
                    b["last_edited_time"]
                        .as_str()
                        .cmp(&a["last_edited_time"].as_str())
                });
                Ok(json!({"results": results, "has_more": false, "next_cursor": null}))
            }
            ("GET", ["data_sources", _]) => Ok(json!({"properties": {
                "Name": {"type": "title"}, "Pages": {"type": "number"}}})),
            ("GET", ["blocks", parent, "children"]) => {
                // Child pages in creation order, and the Books database under the root.
                let mut results: Vec<Value> = self
                    .pages
                    .values()
                    .filter(|p| p["in_trash"] != true && p["parent"]["page_id"] == *parent)
                    .map(|p| json!({"object": "block", "id": p["id"], "type": "child_page"}))
                    .collect();
                if *parent == ROOT {
                    results.push(json!({"object": "block", "id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "type": "child_database"}));
                }
                Ok(json!({"results": results, "has_more": false, "next_cursor": null}))
            }
            ("POST", ["data_sources", ds, "query"]) => {
                let rows: Vec<Value> = self
                    .pages
                    .values()
                    .filter(|p| p["in_trash"] != true && p["parent"]["data_source_id"] == *ds)
                    .cloned()
                    .collect();
                Ok(json!({"results": rows, "has_more": false, "next_cursor": null}))
            }
            ("GET", ["databases", _]) => Ok(json!({
                "object": "database", "title": [{"plain_text": "Books"}],
                "last_edited_time": "2026-12-14T08:00:00.000Z",
                "data_sources": [{"id": DS, "name": "Books"}]})),
            ("GET", ["pages", pid]) => self
                .pages
                .get(*pid)
                .cloned()
                .ok_or_else(|| Self::refused(404, "object_not_found")),
            ("GET", ["pages", pid, "markdown"]) => {
                let p = self
                    .pages
                    .get(*pid)
                    .ok_or_else(|| Self::refused(404, "object_not_found"))?;
                Ok(json!({"object": "page_markdown", "markdown": p["markdown"],
                          "truncated": false, "unknown_block_ids": []}))
            }
            ("PATCH", ["pages", pid, "markdown"]) => {
                let new = body.unwrap()["replace_content"]["new_str"].clone();
                self.pages.get_mut(*pid).unwrap()["markdown"] = new.clone();
                self.touch(pid);
                Ok(json!({"object": "page_markdown", "markdown": new}))
            }
            ("PATCH", ["pages", pid]) => {
                let b = body.unwrap();
                if b["in_trash"] == true {
                    let p = self
                        .pages
                        .get_mut(*pid)
                        .ok_or_else(|| Self::refused(404, "object_not_found"))?;
                    p["in_trash"] = Value::Bool(true);
                }
                if let Some(props) = b["properties"].as_object() {
                    for (k, v) in props {
                        let mut v = v.clone();
                        v["type"] =
                            Value::from(v.as_object().unwrap().keys().next().unwrap().as_str());
                        if let Some(t) = v.get_mut("title") {
                            *t = json!([{"plain_text": t[0]["text"]["content"]}]);
                        }
                        self.pages.get_mut(*pid).unwrap()["properties"][k] = v;
                    }
                }
                self.touch(pid);
                Ok(self.pages[*pid].clone())
            }
            ("POST", ["pages", pid, "move"]) => {
                let parent = body.unwrap()["parent"].clone();
                self.pages.get_mut(*pid).unwrap()["parent"] = parent;
                self.touch(pid);
                Ok(json!({}))
            }
            ("POST", ["pages"]) => {
                let b = body.unwrap();
                let n = 100 + self.pages.len() as u32;
                let title = b["properties"]
                    .as_object()
                    .unwrap()
                    .values()
                    .find_map(|v| v["title"][0]["text"]["content"].as_str())
                    .unwrap()
                    .to_owned();
                let pid = self.page(
                    n,
                    b["parent"].clone(),
                    &title,
                    b["markdown"].as_str().unwrap(),
                );
                for (k, v) in b["properties"].as_object().unwrap() {
                    if let Some(number) = v.get("number") {
                        self.pages.get_mut(&pid).unwrap()["properties"][k]["number"] =
                            number.clone();
                    }
                }
                Ok(self.pages[&pid].clone())
            }
            _ => Err(Self::refused(400, "invalid_request")),
        }
    }

    fn download(&mut self, url: &str) -> Result<Vec<u8>, CallError> {
        assert!(
            !url.contains("api.notion.com"),
            "never the API with a file URL"
        );
        self.downloads.push(url.to_owned());
        Ok(b"\x89PNG".to_vec())
    }
}

fn vault() -> (tempfile::TempDir, Git) {
    let dir = tempfile::tempdir().unwrap();
    let git = Git::at(dir.path());
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "t"],
        &["config", "user.email", "t@t"],
        &["commit", "-q", "--allow-empty", "-m", "start"],
    ] {
        git.ok(args).unwrap();
    }
    Map::new(ROOT, "Second brain", "mac")
        .save(&Service::Notion.map_path(dir.path()))
        .unwrap();
    (dir, git)
}

fn run(
    remote: &mut NotionRemote<FakeNotion>,
    git: &Git,
    now: &str,
) -> super::super::engine::Report {
    step(
        remote,
        &StepContext {
            git,
            machine: "mac",
            now,
        },
    )
    .unwrap()
}

#[test]
fn pages_rows_and_files_come_in_and_edits_go_out() {
    let mut fake = FakeNotion::default();
    fake.page(
        0x1111_1111,
        json!({"type": "workspace"}),
        "Second brain",
        "",
    );
    let root = json!({"type": "page_id", "page_id": ROOT});
    let plan = fake.page(1, root.clone(), "Plan", "# Plan\n\nsee ![](https://prod-files-secure.s3.us-west-2.amazonaws.com/ab/c%20d.png?X-Amz=1)\n");
    let child = fake.page(
        2,
        json!({"type": "page_id", "page_id": plan}),
        "Steps",
        "one\n",
    );
    let row = fake.page(
        3,
        json!({"type": "data_source_id", "data_source_id": DS}),
        "Dune",
        "Good.\n",
    );
    fake.page(
        4,
        json!({"type": "page_id", "page_id": "99999999-0000-0000-0000-000000000000"}),
        "Elsewhere",
        "x\n",
    );

    let (dir, git) = vault();
    let mut remote = NotionRemote::with(fake, ROOT, dir.path().to_path_buf());
    let report = run(&mut remote, &git, "2026-12-14T10:00:00Z");
    assert!(report.error.is_none(), "{report:?}");
    let read = |p: &str| std::fs::read_to_string(dir.path().join(p)).unwrap();

    let note = read("Plan.md");
    assert!(note.contains("](attachments/notion/"), "{note}");
    assert!(!note.contains("X-Amz"));
    let copied: Vec<_> = std::fs::read_dir(dir.path().join(files::DIR))
        .unwrap()
        .collect();
    assert_eq!(copied.len(), 1);
    assert_eq!(read("Plan/Steps.md"), "one\n");
    assert_eq!(read("Books/Dune.md"), "---\nPages: 412\n---\nGood.\n");
    assert!(
        !dir.path().join("Elsewhere.md").exists(),
        "not under the root"
    );
    let map = Map::load(&Service::Notion.map_path(dir.path())).unwrap();
    assert_eq!(
        map.pull_only(),
        ["Plan.md"],
        "a page with Notion-hosted files is pull-only"
    );

    // Edits in the vault reach Notion: the row's property and body, the page's text.
    std::fs::write(
        dir.path().join("Books/Dune.md"),
        "---\nPages: 500\n---\nGreat.\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("Plan/Steps.md"), "one\ntwo\n").unwrap();
    git.ok(&["add", "-A"]).unwrap();
    git.ok(&["commit", "-q", "-m", "edit"]).unwrap();
    let report = run(&mut remote, &git, "2026-12-14T10:05:00Z");
    assert!(report.error.is_none(), "{report:?}");
    let pages = &remote.t.pages;
    assert_eq!(pages[&row]["properties"]["Pages"]["number"], 500);
    assert_eq!(pages[&row]["markdown"], "Great.\n");
    assert_eq!(pages[&child]["markdown"], "one\ntwo\n");

    // A new note under a database folder becomes a row with its properties.
    std::fs::write(
        dir.path().join("Books/Snow Crash.md"),
        "---\nPages: 480\n---\nYes.\n",
    )
    .unwrap();
    git.ok(&["add", "-A"]).unwrap();
    git.ok(&["commit", "-q", "-m", "new"]).unwrap();
    run(&mut remote, &git, "2026-12-14T10:10:00Z");
    let created = remote
        .t
        .pages
        .values()
        .find(|p| p["properties"]["Name"]["title"][0]["plain_text"] == "Snow Crash")
        .expect("created");
    assert_eq!(created["parent"]["data_source_id"], DS);
    assert_eq!(created["properties"]["Pages"]["number"], 480);
    assert_eq!(created["markdown"], "Yes.\n");
}

#[test]
fn ids_come_from_links_or_bare_ids() {
    let want = "1429989f-e8ac-4eff-bc8f-57f56486db54";
    for link in [
        "https://www.notion.so/team/My-Page-1429989fe8ac4effbc8f57f56486db54?pvs=4",
        "https://notion.so/1429989fe8ac4effbc8f57f56486db54#abc",
        "1429989fe8ac4effbc8f57f56486db54",
        "1429989F-E8AC-4EFF-BC8F-57F56486DB54",
    ] {
        assert_eq!(page_id(link).as_deref(), Some(want), "{link}");
    }
    assert_eq!(page_id("https://www.notion.so/My-Page"), None);
}

#[test]
fn file_names_are_stable_across_signatures() {
    let a = files::local_name("https://prod-files-secure.s3.x/ws/f1/My%20pic.png?sig=1").unwrap();
    let b = files::local_name("https://prod-files-secure.s3.x/ws/f1/My%20pic.png?sig=2").unwrap();
    assert_eq!(a, b);
    assert!(a.ends_with("-My pic.png"));
}

#[test]
fn a_missing_root_says_to_share_it() {
    let (dir, _git) = vault();
    let mut remote = NotionRemote::with(FakeNotion::default(), ROOT, dir.path().to_path_buf());
    let err = remote.check_root().unwrap_err();
    assert!(matches!(err, RemoteError::Root(m) if m.contains("Connections")));
}
