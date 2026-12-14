//! The connection step against an in-memory service.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::*;
use crate::brain::git::Git;

#[derive(Debug, Clone)]
struct FakeItem {
    parent: String,
    title: String,
    kind: Kind,
    text: String,
    edited: String,
    trashed: bool,
    lossy: bool,
}

/// A service whose edit times are minutes of 2026-12-14 09:xx, always before the steps' `now`.
struct Fake {
    service: Service,
    items: BTreeMap<String, FakeItem>,
    clock: u32,
    next_id: u32,
    /// Reads left before `Budget`; `None` is unlimited.
    reads_left: Option<usize>,
    calls: Vec<String>,
}

impl Fake {
    fn new(service: Service) -> Self {
        Fake {
            service,
            items: BTreeMap::new(),
            clock: 0,
            next_id: 0,
            reads_left: None,
            calls: Vec::new(),
        }
    }

    fn tick(&mut self) -> String {
        self.clock += 1;
        format!("2026-12-14T09:{:02}:00.000Z", self.clock)
    }

    fn add(&mut self, id: &str, parent: &str, title: &str, kind: Kind, text: &str) {
        let edited = self.tick();
        self.items.insert(
            id.into(),
            FakeItem {
                parent: parent.into(),
                title: title.into(),
                kind,
                text: text.into(),
                edited,
                trashed: false,
                lossy: false,
            },
        );
    }

    fn edit(&mut self, id: &str, f: impl FnOnce(&mut FakeItem)) {
        let edited = self.tick();
        let item = self.items.get_mut(id).unwrap();
        f(item);
        item.edited = edited;
    }

    fn text(&self, id: &str) -> &str {
        &self.items[id].text
    }

    fn live(&self) -> impl Iterator<Item = (&String, &FakeItem)> {
        self.items.iter().filter(|(_, i)| !i.trashed)
    }
}

impl Remote for Fake {
    fn service(&self) -> Service {
        self.service
    }

    fn changed(&mut self, _map: &Map, since: Option<&str>) -> Result<Vec<RemoteItem>, RemoteError> {
        Ok(self
            .live()
            .filter(|(_, i)| since.is_none_or(|s| i.edited.as_str() >= s))
            .map(|(id, i)| RemoteItem {
                id: id.clone(),
                parent: i.parent.clone(),
                title: i.title.clone(),
                edited: i.edited.clone(),
                kind: i.kind,
            })
            .collect())
    }

    fn read(&mut self, id: &str, _at: &Placement<'_>) -> Result<Content, RemoteError> {
        if let Some(left) = self.reads_left.as_mut() {
            if *left == 0 {
                return Err(RemoteError::Budget);
            }
            *left -= 1;
        }
        self.calls.push(format!("read {id}"));
        let item = &self.items[id];
        Ok(Content {
            text: item.text.clone(),
            lossy: item.lossy,
        })
    }

    fn create(
        &mut self,
        at: &Placement<'_>,
        title: &str,
        kind: Kind,
        text: &str,
    ) -> Result<RemoteItem, RemoteError> {
        self.next_id += 1;
        let id = format!("new{}", self.next_id);
        self.calls
            .push(format!("create {title} under {}", at.parent));
        // Like Notion: a row needs a database parent, a page a page parent.
        let parent_is_db = self
            .items
            .get(at.parent)
            .is_some_and(|p| p.kind == Kind::Folder);
        if at.under_folder != parent_is_db {
            return Err(RemoteError::Gone(format!(
                "{} is not a data source",
                at.parent
            )));
        }
        // Like Notion: whatever HaryX creates is a page (it never creates databases).
        let _ = kind;
        self.add(&id, at.parent, title, Kind::Note, text);
        let item = &self.items[&id];
        Ok(RemoteItem {
            id,
            parent: item.parent.clone(),
            title: title.into(),
            edited: item.edited.clone(),
            kind: Kind::Note,
        })
    }

    fn write(&mut self, id: &str, _at: &Placement<'_>, text: &str) -> Result<Written, RemoteError> {
        self.calls.push(format!("write {id}"));
        self.edit(id, |i| i.text = text.into());
        Ok(Written {
            edited: Some(self.items[id].edited.clone()),
            text: None,
        })
    }

    fn rename(
        &mut self,
        id: &str,
        _kind: Kind,
        _at: &Placement<'_>,
        title: &str,
    ) -> Result<(), RemoteError> {
        self.calls.push(format!("rename {id} {title}"));
        self.edit(id, |i| i.title = title.into());
        Ok(())
    }

    fn move_to(&mut self, id: &str, at: &Placement<'_>) -> Result<(), RemoteError> {
        self.calls.push(format!("move {id} {}", at.parent));
        let parent = at.parent.to_owned();
        self.edit(id, |i| i.parent = parent);
        Ok(())
    }

    fn trash(&mut self, id: &str, _kind: Kind) -> Result<(), RemoteError> {
        self.calls.push(format!("trash {id}"));
        match self.items.get_mut(id) {
            Some(i) if !i.trashed => {
                i.trashed = true;
                Ok(())
            }
            _ => Err(RemoteError::Gone(id.into())),
        }
    }
}

struct Vault {
    _dir: tempfile::TempDir,
    root: PathBuf,
    git: Git,
    /// Minutes after 10:00 of the steps' `now`.
    minute: u32,
}

impl Vault {
    fn new(service: Service) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        let git = Git::at(&root);
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "t"],
            &["config", "user.email", "t@t"],
            &["commit", "-q", "--allow-empty", "-m", "start"],
        ] {
            git.ok(args).unwrap();
        }
        Map::new("root", "Second brain", "mac")
            .save(&service.map_path(&root))
            .unwrap();
        git.ok(&["add", "-A"]).unwrap();
        git.ok(&["commit", "-q", "-m", "connect"]).unwrap();
        Vault {
            _dir: dir,
            root,
            git,
            minute: 0,
        }
    }

    fn step(&mut self, remote: &mut Fake) -> Report {
        self.minute += 5;
        let now = format!("2026-12-14T10:{:02}:00Z", self.minute);
        let report = step(
            remote,
            &StepContext {
                git: &self.git,
                machine: "mac",
                now: &now,
            },
        )
        .unwrap();
        // What a sync does for the user's own edits before the next step.
        self.git.ok(&["add", "-A"]).unwrap();
        if !self
            .git
            .run(&["diff", "--cached", "--quiet"])
            .unwrap()
            .success()
        {
            self.git.ok(&["commit", "-q", "-m", "edit"]).unwrap();
        }
        report
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn write(&self, path: &str, text: &str) {
        let full = self.root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn exists(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }

    fn map(&self, service: Service) -> Map {
        Map::load(&service.map_path(&self.root)).unwrap()
    }

    fn rename(&self, from: &str, to: &str) {
        let to = self.root.join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::rename(self.root.join(from), to).unwrap();
    }
}

fn notion_with_pages() -> Fake {
    let mut fake = Fake::new(Service::Notion);
    fake.add("p1", "root", "Projects", Kind::Note, "# Projects\n");
    fake.add(
        "p2",
        "p1",
        "HaryX",
        Kind::Note,
        "line one\nline two\nline three\n",
    );
    fake.add("db", "root", "Reading list", Kind::Folder, "");
    fake.add(
        "r1",
        "db",
        "Dune: Messiah?",
        Kind::Note,
        "---\nstatus: \"read\"\n---\n",
    );
    fake
}

#[test]
fn the_first_step_imports_pages_children_as_folders() {
    let mut fake = notion_with_pages();
    let mut vault = Vault::new(Service::Notion);
    let report = vault.step(&mut fake);
    assert!(report.committed);
    assert_eq!(vault.read("Projects.md"), "# Projects\n");
    assert_eq!(
        vault.read("Projects/HaryX.md"),
        "line one\nline two\nline three\n"
    );
    assert!(vault.exists("Reading list"));
    assert!(vault.exists("Reading list/Dune- Messiah-.md"));
    let map = vault.map(Service::Notion);
    assert!(!map.importing);
    assert_eq!(map.notes(), 3);
    assert!(
        map.items
            .values()
            .all(|i| i.kind == Kind::Folder || !i.hash.is_empty())
    );
    assert!(
        fake.calls.iter().all(|c| c.starts_with("read")),
        "{:?}",
        fake.calls
    );

    fake.calls.clear();
    let again = vault.step(&mut fake);
    assert_eq!(again.pulled + again.pushed, 0, "{again:?}");
    assert!(!again.committed);
    assert!(
        fake.calls.is_empty(),
        "nothing read twice: {:?}",
        fake.calls
    );
}

#[test]
fn edits_go_both_ways() {
    let mut fake = notion_with_pages();
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);
    vault.write("Projects/HaryX.md", "line one\nchanged here\nline three\n");
    vault.step(&mut fake);
    assert_eq!(fake.text("p2"), "line one\nchanged here\nline three\n");

    fake.edit("p1", |i| i.text = "# Projects\n\nfrom Notion\n".into());
    let report = vault.step(&mut fake);
    assert_eq!(report.pulled, 1);
    assert_eq!(vault.read("Projects.md"), "# Projects\n\nfrom Notion\n");
    let quiet = vault.step(&mut fake);
    assert_eq!(
        (quiet.pulled, quiet.pushed),
        (0, 0),
        "our own write is not pushed back"
    );
}

#[test]
fn both_sides_changed_merges_or_holds_the_push() {
    let mut fake = notion_with_pages();
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);

    // Lines far apart: one clean merge, sent to Notion.
    let base = "one\ntwo\nthree\nfour\nfive\n";
    vault.write("Projects/HaryX.md", base);
    vault.step(&mut fake);
    vault.write("Projects/HaryX.md", "ONE\ntwo\nthree\nfour\nfive\n");
    fake.edit("p2", |i| i.text = "one\ntwo\nthree\nfour\nFIVE\n".into());
    let report = vault.step(&mut fake);
    assert!(report.conflicts.is_empty(), "{report:?}");
    let merged = "ONE\ntwo\nthree\nfour\nFIVE\n";
    assert_eq!(vault.read("Projects/HaryX.md"), merged);
    assert_eq!(fake.text("p2"), merged);

    // The same line: markers in the vault, Notion keeps its text.
    vault.write("Projects/HaryX.md", "ONE\nvault says\nthree\nfour\nFIVE\n");
    fake.edit("p2", |i| {
        i.text = "ONE\nnotion says\nthree\nfour\nFIVE\n".into()
    });
    let report = vault.step(&mut fake);
    assert_eq!(report.conflicts, ["Projects/HaryX.md"]);
    let note = vault.read("Projects/HaryX.md");
    assert!(
        note.contains("<<<<<<< vault") && note.contains(">>>>>>> Notion"),
        "{note}"
    );
    assert_eq!(fake.text("p2"), "ONE\nnotion says\nthree\nfour\nFIVE\n");
    let held = vault.step(&mut fake);
    assert_eq!(held.conflicts, ["Projects/HaryX.md"], "still held");

    vault.write("Projects/HaryX.md", "ONE\nboth say\nthree\nfour\nFIVE\n");
    let report = vault.step(&mut fake);
    assert!(report.conflicts.is_empty());
    assert_eq!(fake.text("p2"), "ONE\nboth say\nthree\nfour\nFIVE\n");
}

#[test]
fn renames_and_moves_go_both_ways() {
    let mut fake = notion_with_pages();
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);

    // Renamed in Notion: the note and its children folder move.
    fake.edit("p1", |i| i.title = "Work".into());
    vault.step(&mut fake);
    assert!(vault.exists("Work.md") && !vault.exists("Projects.md"));
    assert_eq!(
        vault.read("Work/HaryX.md"),
        "line one\nline two\nline three\n"
    );

    // Moved and renamed in the vault: Notion follows.
    vault.rename("Work/HaryX.md", "HaryX app.md");
    fake.calls.clear();
    vault.step(&mut fake);
    assert_eq!(fake.items["p2"].parent, "root");
    assert_eq!(fake.items["p2"].title, "HaryX app");
    assert!(
        !fake
            .calls
            .iter()
            .any(|c| c.starts_with("create") || c.starts_with("trash"))
    );
    assert_eq!(vault.map(Service::Notion).items["p2"].path, "HaryX app.md");
}

#[test]
fn deletions_go_to_the_trash_both_ways() {
    let mut fake = notion_with_pages();
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);
    std::fs::remove_file(vault.root.join("Reading list/Dune- Messiah-.md")).unwrap();
    vault.step(&mut fake);
    assert!(fake.items["r1"].trashed);

    // Trashed in Notion: gone from the vault at the next full scan.
    fake.items.get_mut("p2").unwrap().trashed = true;
    let mut map = vault.map(Service::Notion);
    map.scanned_at = Some("2026-12-14T00:00:00Z".into());
    map.save(&Service::Notion.map_path(&vault.root)).unwrap();
    vault.step(&mut fake);
    assert!(!vault.exists("Projects/HaryX.md"));
    assert!(!vault.map(Service::Notion).items.contains_key("p2"));
}

#[test]
fn new_vault_notes_are_created_parents_first() {
    let mut fake = notion_with_pages();
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);
    vault.write("Ideas.md", "# Ideas\n");
    vault.write("Ideas/Garden.md", "seeds\n");
    vault.write("Trips/2027/Hanoi.md", "pho\n");
    vault.write("Reading list/Snow Crash.md", "---\nstatus: \"want\"\n---\n");
    vault.write("photo.png", "not a note");
    vault.step(&mut fake);
    let title_parent = |title: &str| {
        fake.live()
            .find(|(_, i)| i.title == title)
            .map(|(id, i)| (id.clone(), i.parent.clone(), i.kind))
            .unwrap_or_else(|| panic!("no {title}: {:?}", fake.calls))
    };
    let (ideas, root, _) = title_parent("Ideas");
    assert_eq!(root, "root");
    assert_eq!(title_parent("Garden").1, ideas);
    let (trips, _, kind) = title_parent("Trips");
    assert_eq!(kind, Kind::Note, "Notion makes a page for a vault folder");
    assert!(!vault.exists("Trips.md"));
    let (year, parent, _) = title_parent("2027");
    assert_eq!(parent, trips);
    assert_eq!(title_parent("Hanoi").1, year);
    assert_eq!(title_parent("Snow Crash").1, "db");
    assert!(fake.live().all(|(_, i)| i.title != "photo"));
    let quiet = vault.step(&mut fake);
    assert_eq!(
        (quiet.pulled, quiet.pushed),
        (0, 0),
        "{quiet:?} {:?}",
        fake.calls
    );
}

#[test]
fn a_spent_budget_resumes_on_the_next_step() {
    let mut fake = notion_with_pages();
    fake.reads_left = Some(1);
    let mut vault = Vault::new(Service::Notion);
    let report = vault.step(&mut fake);
    assert!(report.budget_spent);
    assert!(vault.map(Service::Notion).importing);
    fake.reads_left = None;
    vault.step(&mut fake);
    let map = vault.map(Service::Notion);
    assert!(!map.importing);
    assert_eq!(map.notes(), 3);
}

#[test]
fn pull_only_notes_are_never_pushed() {
    let mut fake = notion_with_pages();
    fake.items.get_mut("p1").unwrap().lossy = true;
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);
    assert_eq!(vault.map(Service::Notion).pull_only(), ["Projects.md"]);
    vault.write("Projects.md", "# Projects\nlocal\n");
    vault.step(&mut fake);
    assert_eq!(fake.text("p1"), "# Projects\n");
}

#[test]
fn not_connected_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let git = Git::at(dir.path());
    git.ok(&["init", "-q"]).unwrap();
    let report = step(
        &mut Fake::new(Service::Notion),
        &StepContext {
            git: &git,
            machine: "mac",
            now: "2026-12-14T10:00:00Z",
        },
    )
    .unwrap();
    assert_eq!(report, Report::default());
    assert!(!Path::new(&dir.path().join(MAP_DIR)).exists());
}

#[test]
fn the_vault_wide_notion_leaves_haryx_areas_and_drawings_alone() {
    let mut fake = notion_with_pages();
    fake.add(
        "a1",
        "root",
        "attachments",
        Kind::Note,
        "named like a reserved folder\n",
    );
    fake.add("a2", "a1", "Child", Kind::Note, "under it\n");
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);
    // A page named like a reserved area takes a numbered name, and so does its children folder.
    assert_eq!(
        vault.read("attachments (2).md"),
        "named like a reserved folder\n"
    );
    assert_eq!(vault.read("attachments (2)/Child.md"), "under it\n");

    vault.write("AGENTS.md", "# rules\n");
    vault.write("drawings/Plan.excalidraw.md", "drawing\n");
    vault.write("Sketch.excalidraw.md", "drawing\n");
    vault.write("attachments/Paper.md", "kept out\n");
    vault.write(".obsidian/snippets/x.md", "settings\n");
    vault.write("inbox/Thought.md", "goes up\n");
    vault.step(&mut fake);
    let titles: Vec<String> = fake.live().map(|(_, i)| i.title.clone()).collect();
    assert!(titles.contains(&"Thought".to_owned()), "{titles:?}");
    for kept in [
        "AGENTS", "Plan", "Sketch", "Paper", "Board", "x", "drawings",
    ] {
        assert!(
            !titles.iter().any(|t| t.starts_with(kept)),
            "{kept} sent: {titles:?}"
        );
    }
    let quiet = vault.step(&mut fake);
    assert_eq!((quiet.pulled, quiet.pushed), (0, 0), "{quiet:?}");
}

#[test]
fn the_notion_area_is_the_vault_less_reserved_paths() {
    let n = Service::Notion;
    assert!(n.owns_note("Ideas.md") && n.owns_note("inbox/a.md") && n.owns_note("notion/a.md"));
    for not in [
        "AGENTS.md",
        "attachments/a.md",
        "drawings/a.md",
        "a.excalidraw.md",
        ".obsidian/a.md",
        "x/.trash/a.md",
        "photo.png",
    ] {
        assert!(!n.owns_note(not), "{not}");
    }
}

#[test]
fn the_first_connect_merges_two_full_sides_without_losing_either() {
    let mut fake = notion_with_pages();
    fake.add("i1", "root", "Ideas", Kind::Note, "from notion\n");
    let mut vault = Vault::new(Service::Notion);
    vault.write("Ideas.md", "from obsidian\n");
    vault.write("Projects/Obsidian only.md", "mine\n");
    vault.step(&mut fake);
    vault.step(&mut fake);
    // Both "Ideas" survive; the vault's folder of the same name joins Notion's page.
    assert_eq!(vault.read("Ideas.md"), "from obsidian\n");
    assert_eq!(vault.read("Ideas (2).md"), "from notion\n");
    assert_eq!(vault.read("Projects.md"), "# Projects\n");
    let live: Vec<(String, String)> = fake
        .live()
        .map(|(_, i)| (i.title.clone(), i.parent.clone()))
        .collect();
    assert!(
        live.contains(&("Obsidian only".into(), "p1".into())),
        "{live:?}"
    );
    assert_eq!(
        fake.live()
            .filter(|(_, i)| i.title.starts_with("Ideas"))
            .count(),
        2,
        "{live:?}"
    );
    let quiet = vault.step(&mut fake);
    assert_eq!(
        (quiet.pulled, quiet.pushed),
        (0, 0),
        "{quiet:?} {:?}",
        fake.calls
    );
}

#[test]
fn a_vault_folder_without_a_note_stays_a_folder_through_notion() {
    let mut fake = notion_with_pages();
    let mut vault = Vault::new(Service::Notion);
    vault.write("AWS/Certification/GenAI Pro/Embeddings.md", "dense\n");
    for _ in 0..4 {
        vault.step(&mut fake);
    }
    // Same folders, no notes made up for them, nothing renamed.
    assert_eq!(
        vault.read("AWS/Certification/GenAI Pro/Embeddings.md"),
        "dense\n"
    );
    for made_up in ["AWS.md", "AWS/Certification.md", "AWS.md.md"] {
        assert!(!vault.exists(made_up), "{made_up}");
    }
    let quiet = vault.step(&mut fake);
    assert_eq!((quiet.pulled, quiet.pushed), (0, 0), "{quiet:?}");
    // In Notion: a page per folder, the note a page under the innermost.
    let page = |title: &str| {
        fake.live()
            .find(|(_, i)| i.title == title)
            .map(|(id, i)| (id.clone(), i.parent.clone(), i.kind))
            .unwrap_or_else(|| panic!("no page {title}"))
    };
    let (aws, _, kind) = page("AWS");
    assert_eq!(kind, Kind::Note, "a page, not a database");
    let (cert, parent, _) = page("Certification");
    assert_eq!(parent, aws);
    let (gen_ai, parent, _) = page("GenAI Pro");
    assert_eq!(parent, cert);
    assert_eq!(page("Embeddings").1, gen_ai);

    // Text written on the folder's page in Notion becomes the folder's note.
    fake.edit(&aws, |i| i.text = "about AWS\n".into());
    vault.step(&mut fake);
    assert_eq!(vault.read("AWS.md"), "about AWS\n");
    assert_eq!(
        vault.read("AWS/Certification/GenAI Pro/Embeddings.md"),
        "dense\n"
    );
    let quiet = vault.step(&mut fake);
    assert_eq!((quiet.pulled, quiet.pushed), (0, 0), "{quiet:?}");
}

#[test]
fn a_new_machine_gets_empty_parent_pages_as_folders() {
    let mut fake = Fake::new(Service::Notion);
    fake.add("a", "root", "AWS", Kind::Note, "");
    fake.add("c", "a", "Certification", Kind::Note, "");
    fake.add("n", "c", "Embeddings", Kind::Note, "dense\n");
    fake.add("w", "root", "Welcome", Kind::Note, "hi\n");
    let mut vault = Vault::new(Service::Notion);
    vault.step(&mut fake);
    assert_eq!(vault.read("AWS/Certification/Embeddings.md"), "dense\n");
    for made_up in ["AWS.md", "AWS/Certification.md"] {
        assert!(!vault.exists(made_up), "{made_up}");
    }
    let quiet = vault.step(&mut fake);
    assert_eq!((quiet.pulled, quiet.pushed), (0, 0), "{quiet:?}");
}
