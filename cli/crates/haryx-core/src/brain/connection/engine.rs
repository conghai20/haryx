//! One connection step, run by the connection's machine inside a sync (after the merge, before the
//! push): bring the service's changes into the vault folder, send the folder's changes to the
//! service, commit the result.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use super::map::{Kind, Map, MapItem};
use super::names::{self, dir_of, title_of};
use super::{FULL_SCAN_HOURS, Placement, Remote, RemoteError, RemoteItem, Service, text_hash};
use crate::brain::git::{Git, GitError, split_z};
use crate::brain::sync::has_markers;

/// What a step needs from the sync around it.
pub struct StepContext<'a> {
    pub git: &'a Git,
    pub machine: &'a str,
    /// Now, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub now: &'a str,
}

/// What one step did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Notes and folders taken in from the service.
    pub pulled: usize,
    /// Notes and folders sent to the service (written, created, moved, renamed, trashed).
    pub pushed: usize,
    /// Notes holding conflict markers: their push waits until the markers are gone.
    pub conflicts: Vec<String>,
    /// The step stopped or skipped items for this reason.
    pub error: Option<RemoteError>,
    /// The request budget ran out; the rest waits for the next tick.
    pub budget_spent: bool,
    /// A commit was made.
    pub committed: bool,
    /// Files the service holds that could not be copied into the vault.
    pub skipped_files: Vec<crate::brain::config::SkippedFile>,
}

/// Run one step of `remote`'s connection. A missing map (not connected) does nothing.
pub fn step(remote: &mut dyn Remote, ctx: &StepContext<'_>) -> Result<Report, GitError> {
    let service = remote.service();
    let vault = ctx.git.dir.clone();
    let map_path = service.map_path(&vault);
    let Some(loaded) = Map::load(&map_path) else {
        return Ok(Report::default());
    };
    // git refuses a pathspec that matches nothing; an empty folder is fine.
    std::fs::create_dir_all(vault.join(service.folder())).map_err(|e| GitError::Failed {
        args: "create the connection folder".into(),
        stderr: e.to_string(),
    })?;
    let mut run = Run {
        remote,
        ctx,
        service,
        vault: &vault,
        map: loaded.clone(),
        report: Report::default(),
        agreed: HashSet::new(),
    };
    let result = run.pull().and_then(|()| run.push());
    match result {
        Ok(()) => {}
        Err(Stop::Remote(RemoteError::Budget)) => run.report.budget_spent = true,
        Err(Stop::Remote(e)) => run.report.error = Some(e),
        Err(Stop::Git(e)) => return Err(e),
    }
    run.settle_hashes()?;
    let Run {
        mut map,
        mut report,
        remote,
        ..
    } = run;
    report.skipped_files = remote.take_skipped();
    if map != loaded || stale(map.checked_at.as_deref(), ctx.now, FULL_SCAN_HOURS) {
        map.checked_at = Some(ctx.now.to_owned());
        map.save(&map_path).map_err(|e| GitError::Failed {
            args: "write the connection map".into(),
            stderr: e.to_string(),
        })?;
    }
    report.committed = commit(ctx, service)?;
    Ok(report)
}

/// Why a step stopped early.
enum Stop {
    Remote(RemoteError),
    Git(GitError),
}

impl From<RemoteError> for Stop {
    fn from(e: RemoteError) -> Self {
        Stop::Remote(e)
    }
}

impl From<GitError> for Stop {
    fn from(e: GitError) -> Self {
        Stop::Git(e)
    }
}

impl From<std::io::Error> for Stop {
    fn from(e: std::io::Error) -> Self {
        Stop::Git(GitError::Failed {
            args: "write the vault".into(),
            stderr: e.to_string(),
        })
    }
}

struct Run<'r, 'c> {
    remote: &'r mut dyn Remote,
    ctx: &'c StepContext<'c>,
    service: Service,
    vault: &'c Path,
    map: Map,
    report: Report,
    /// Items whose vault note now holds what both sides agree on: their `hash` becomes the
    /// note's blob once staged.
    agreed: HashSet<String>,
}

impl Run<'_, '_> {
    fn folder(&self) -> &'static str {
        self.service.folder()
    }

    fn ext(&self) -> &'static str {
        self.service.extension()
    }

    fn placement(&self, parent: &str) -> (String, bool) {
        let under_folder = self.map.items.get(parent).is_some_and(|i| i.database);
        (parent.to_owned(), under_folder)
    }

    /// Blobs of the notes in the folder as staged now.
    fn blobs(&self) -> Result<BTreeMap<String, String>, GitError> {
        let git = self.ctx.git;
        let specs = self.service.pathspecs();
        let specs: Vec<&str> = specs.iter().map(String::as_str).collect();
        git.ok(&[&["add", "-A", "--"][..], &specs].concat())?;
        let out = git.ok(&[&["ls-files", "-s", "-z", "--"][..], &specs].concat())?;
        Ok(split_z(&out)
            .into_iter()
            .filter_map(|line| {
                let (meta, path) = line.split_once('\t')?;
                let sha = meta.split(' ').nth(1)?;
                Some((path.to_owned(), sha.to_owned()))
            })
            .collect())
    }

    /// Notes of this connection in the vault (`Service::owns_note`).
    fn is_note(&self, path: &str) -> bool {
        self.service.owns_note(path)
    }

    // ---- pull -------------------------------------------------------------------------------

    fn pull(&mut self) -> Result<(), Stop> {
        let full = self.map.importing
            || self.map.items.is_empty()
            || stale(
                self.map.scanned_at.as_deref(),
                self.ctx.now,
                FULL_SCAN_HOURS,
            );
        let since = if full { None } else { self.map.cursor.clone() };
        let listed = self.remote.changed(&self.map, since.as_deref())?;
        let ordered = parents_first(&self.map, listed);
        let before = self.blobs()?;
        let parents: HashSet<String> = ordered.iter().map(|i| i.parent.clone()).collect();
        let mut newest = self.map.cursor.clone();
        for item in &ordered {
            self.pull_one(item, &before, &parents)?;
            if newest.as_deref().is_none_or(|n| later(&item.edited, n)) {
                newest = Some(item.edited.clone());
            }
        }
        if full {
            let seen: HashSet<&str> = ordered.iter().map(|i| i.id.as_str()).collect();
            let mut gone: Vec<(String, MapItem)> = self
                .map
                .items
                .iter()
                .filter(|(id, _)| !seen.contains(id.as_str()))
                .map(|(id, item)| (id.clone(), item.clone()))
                .collect();
            gone.sort_by_key(|(_, item)| std::cmp::Reverse(item.path.matches('/').count()));
            for (id, item) in gone {
                self.remove_deleted(&id, &item, &before)?;
            }
            self.map.scanned_at = Some(self.ctx.now.to_owned());
            self.map.importing = false;
        }
        self.map.cursor = newest;
        Ok(())
    }

    fn pull_one(
        &mut self,
        item: &RemoteItem,
        before: &BTreeMap<String, String>,
        parents: &HashSet<String>,
    ) -> Result<(), Stop> {
        let (folder, ext) = (self.folder(), self.ext());
        let Some(dir) = self.map.children_dir(&item.parent, folder, ext) else {
            return Ok(());
        };
        let existing = self.map.items.get(&item.id).cloned();
        // A page made for a vault folder with no note of its own stays a folder while the page
        // has no text (`pull_page_folder`).
        let page_folder = item.kind == Kind::Note
            && match &existing {
                Some(e) => e.kind == Kind::Folder && !e.database,
                // New: a page with child pages and no text is a folder in the vault.
                None => parents.contains(&item.id) && self.is_empty_page(item)?,
            };
        let as_kind = if page_folder { Kind::Folder } else { item.kind };
        let suffix = if as_kind == Kind::Note { ext } else { "" };
        let stem = names::file_stem(&item.title);
        let service = self.service;
        let wanted = names::unique(&dir, &stem, suffix, |p| {
            // Outside the area (a reserved name at the vault root): take a numbered name, for
            // the note and for the folder its children go in.
            let children = p
                .strip_suffix(suffix)
                .filter(|c| !suffix.is_empty() && !c.is_empty());
            if !service.in_area(p) || children.is_some_and(|c| !service.in_area(c)) {
                return true;
            }
            let ours = existing.as_ref().is_some_and(|e| e.path == p);
            !ours && (self.map.by_path(p).is_some() || self.vault.join(p).exists())
        });
        let mut path = existing
            .as_ref()
            .map_or_else(|| wanted.clone(), |e| e.path.clone());
        if let Some(ex) = &existing
            && ex.path != wanted
            && self.vault.join(&ex.path).exists()
        {
            self.move_in_vault(&ex.path, &wanted, ex.kind)?;
            path = wanted.clone();
            self.report.pulled += 1;
        }
        let mut record = existing.clone().unwrap_or_default();
        record.path = path.clone();
        record.kind = as_kind;
        record.parent = item.parent.clone();
        record.title = item.title.clone();
        if page_folder {
            return self.pull_page_folder(item, record);
        }
        if item.kind == Kind::Folder {
            record.database = true;
            std::fs::create_dir_all(self.vault.join(&path))?;
            if existing.is_none() {
                self.report.pulled += 1;
            }
            record.edited = item.edited.clone();
            self.map.items.insert(item.id.clone(), record);
            return Ok(());
        }
        if let Some(ex) = &existing
            && ex.edited == item.edited
            && !ex.remote_hash.is_empty()
            && read_after_minute(&ex.edited, &ex.seen)
        {
            self.map.items.insert(item.id.clone(), record);
            return Ok(());
        }
        let (parent, under_folder) = self.placement(&item.parent);
        let content = self.remote.read(
            &item.id,
            &Placement {
                parent: &parent,
                under_folder,
            },
        )?;
        let remote_hash = text_hash(&content.text);
        record.edited = item.edited.clone();
        record.seen = self.ctx.now.to_owned();
        record.pull_only = content.lossy;
        // Notion stores a few things differently than the vault wrote them (the first `# Title`
        // becomes the page title, `rust` fences become `rs`). When that is all that differs,
        // the vault's text stands and the two sides agree.
        let content = match existing.as_ref().map(|e| self.vault.join(&e.path)) {
            Some(full) if full.is_file() => {
                let mine = std::fs::read_to_string(&full).unwrap_or_default();
                let text = if same_but_for_notion(&mine, &content.text, &item.title) {
                    mine
                } else {
                    in_vault_form(&mine, &content.text, &item.title)
                };
                super::Content {
                    text,
                    lossy: content.lossy,
                }
            }
            _ => content,
        };
        if existing
            .as_ref()
            .is_some_and(|e| e.remote_hash == remote_hash)
        {
            self.map.items.insert(item.id.clone(), record);
            return Ok(());
        }
        record.remote_hash = remote_hash;
        let vault_blob = existing.as_ref().and_then(|e| before.get(&e.path));
        if let Some(ex) = &existing
            && vault_blob.is_none()
            && let Some(moved) = self.moved_in_vault(&ex.hash, before)
        {
            // Moved in the vault since: the service's text goes where the note is now.
            path = moved;
            record.path = path.clone();
        }
        let full = self.vault.join(&path);
        let agreed = match (&existing, vault_blob) {
            (Some(ex), Some(blob)) if *blob != ex.hash => {
                self.both_changed(&path, &ex.hash, &content.text)?
            }
            _ => {
                write_note(&full, &content.text)?;
                true
            }
        };
        if agreed {
            self.agreed.insert(item.id.clone());
        }
        self.report.pulled += 1;
        self.map.items.insert(item.id.clone(), record);
        Ok(())
    }

    /// A new page with no text of its own.
    fn is_empty_page(&mut self, item: &RemoteItem) -> Result<bool, Stop> {
        let (parent, under_folder) = self.placement(&item.parent);
        let content = self.remote.read(
            &item.id,
            &Placement {
                parent: &parent,
                under_folder,
            },
        )?;
        Ok(content.text.trim().is_empty())
    }

    /// A page standing for a vault folder: stays a folder while empty. Once it has text in Notion,
    /// the text becomes the folder's note (`X/` gains `X.md`) and the item a note.
    fn pull_page_folder(&mut self, item: &RemoteItem, mut record: MapItem) -> Result<(), Stop> {
        std::fs::create_dir_all(self.vault.join(&record.path))?;
        let is_new = !self.map.items.contains_key(&item.id);
        if is_new {
            // Just read and found empty (`is_empty_page`).
            record.edited = item.edited.clone();
            self.report.pulled += 1;
            self.map.items.insert(item.id.clone(), record);
            return Ok(());
        }
        let unchanged = record.edited == item.edited;
        record.edited = item.edited.clone();
        if unchanged {
            self.map.items.insert(item.id.clone(), record);
            return Ok(());
        }
        let (parent, under_folder) = self.placement(&item.parent);
        let content = self.remote.read(
            &item.id,
            &Placement {
                parent: &parent,
                under_folder,
            },
        )?;
        if content.text.trim().is_empty() {
            self.map.items.insert(item.id.clone(), record);
            return Ok(());
        }
        let note = format!("{}{}", record.path, self.ext());
        if self.vault.join(&note).exists() {
            // The vault made the same note meanwhile: leave the page a folder, nothing is lost.
            self.map.items.insert(item.id.clone(), record);
            return Ok(());
        }
        write_note(&self.vault.join(&note), &content.text)?;
        record.kind = Kind::Note;
        record.path = note;
        record.seen = self.ctx.now.to_owned();
        record.remote_hash = text_hash(&content.text);
        record.pull_only = content.lossy;
        self.agreed.insert(item.id.clone());
        self.report.pulled += 1;
        self.map.items.insert(item.id.clone(), record);
        Ok(())
    }

    /// An unmapped note in the vault holding `blob`: where a mapped note was moved.
    fn moved_in_vault(&self, blob: &str, before: &BTreeMap<String, String>) -> Option<String> {
        if blob.is_empty() {
            return None;
        }
        before
            .iter()
            .find(|(p, sha)| *sha == blob && self.is_note(p) && self.map.by_path(p).is_none())
            .map(|(p, _)| p.clone())
    }

    /// The note changed in the vault and in the service since they last agreed. `true` when the
    /// vault now holds the service's text.
    fn both_changed(&mut self, path: &str, base_blob: &str, theirs: &str) -> Result<bool, Stop> {
        let full = self.vault.join(path);
        let base = if base_blob.is_empty() {
            String::new()
        } else {
            // Untrimmed: `ok` drops the last newline, which would make the last line differ.
            self.ctx
                .git
                .run(&["cat-file", "blob", base_blob])
                .ok()
                .filter(|o| o.success())
                .map(|o| o.stdout)
                .unwrap_or_default()
        };
        let (merged, clean) = merge_file(self.ctx.git, &full, &base, theirs, self.service)?;
        write_note(&full, &merged)?;
        if !clean {
            self.report.conflicts.push(path.to_owned());
        }
        // A clean merge differs from the service's text: the push sends it.
        Ok(false)
    }

    /// Rename a note (with its children folder) or a folder inside the vault, and the map's paths.
    fn move_in_vault(&mut self, from: &str, to: &str, kind: Kind) -> Result<(), Stop> {
        let ext = self.ext();
        if let Some(dir) = Path::new(&self.vault.join(to)).parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::rename(self.vault.join(from), self.vault.join(to))?;
        let (old_dir, new_dir) = match kind {
            Kind::Folder => (from.to_owned(), to.to_owned()),
            Kind::Note => (
                from.strip_suffix(ext).unwrap_or(from).to_owned(),
                to.strip_suffix(ext).unwrap_or(to).to_owned(),
            ),
        };
        if kind == Kind::Note && self.vault.join(&old_dir).is_dir() {
            std::fs::rename(self.vault.join(&old_dir), self.vault.join(&new_dir))?;
        }
        let prefix = format!("{old_dir}/");
        for item in self.map.items.values_mut() {
            if item.path == from {
                item.path = to.to_owned();
            } else if let Some(rest) = item.path.strip_prefix(&prefix) {
                item.path = format!("{new_dir}/{rest}");
            }
        }
        Ok(())
    }

    /// The service no longer has the item (found by a full scan). An unchanged note goes; a note
    /// changed in the vault stays and goes up again as a new item.
    fn remove_deleted(
        &mut self,
        id: &str,
        item: &MapItem,
        before: &BTreeMap<String, String>,
    ) -> Result<(), Stop> {
        self.map.items.remove(id);
        let full = self.vault.join(&item.path);
        match item.kind {
            Kind::Note if before.get(&item.path) == Some(&item.hash) => {
                if full.is_file() {
                    std::fs::remove_file(&full)?;
                }
                let children = item.path.strip_suffix(self.ext()).unwrap_or(&item.path);
                remove_if_empty(&self.vault.join(children));
            }
            Kind::Note => {}
            Kind::Folder => remove_if_empty(&full),
        }
        self.report.pulled += 1;
        Ok(())
    }

    // ---- push -------------------------------------------------------------------------------

    fn push(&mut self) -> Result<(), Stop> {
        self.settle_hashes()?;
        let blobs = self.blobs()?;
        self.find_moves(&blobs);
        let ids: Vec<String> = self.map.items.keys().cloned().collect();
        for id in &ids {
            self.push_existing(id, &blobs)?;
        }
        self.push_new(&blobs)?;
        Ok(())
    }

    /// A note gone from its path whose blob sits, unmapped, at another path was moved there.
    fn find_moves(&mut self, blobs: &BTreeMap<String, String>) {
        let mapped: HashSet<String> = self.map.items.values().map(|i| i.path.clone()).collect();
        let mut unmapped: Vec<(&String, &String)> = blobs
            .iter()
            .filter(|(p, _)| self.is_note(p) && !mapped.contains(*p))
            .collect();
        for item in self.map.items.values_mut() {
            if item.kind != Kind::Note || blobs.contains_key(&item.path) || item.hash.is_empty() {
                continue;
            }
            if let Some(at) = unmapped.iter().position(|(_, sha)| **sha == item.hash) {
                item.path = unmapped.remove(at).0.clone();
            }
        }
    }

    fn push_existing(&mut self, id: &str, blobs: &BTreeMap<String, String>) -> Result<(), Stop> {
        let Some(item) = self.map.items.get(id).cloned() else {
            return Ok(());
        };
        let ext = self.ext();
        let present = match item.kind {
            Kind::Note => blobs.contains_key(&item.path),
            Kind::Folder => self.vault.join(&item.path).is_dir(),
        };
        if !present {
            match self.remote.trash(id, item.kind) {
                Ok(()) | Err(RemoteError::Gone(_)) => {}
                Err(e) => return Err(e.into()),
            }
            self.map.items.remove(id);
            self.report.pushed += 1;
            return Ok(());
        }
        // Where the vault has it now: the parent from its folder, the title from its name.
        let dir = dir_of(&item.path);
        let Some((parent, under_folder)) = self.ensure_dir(dir)? else {
            return Ok(());
        };
        let title_now = match item.kind {
            Kind::Note => title_of(&item.path, ext),
            Kind::Folder => item
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&item.path)
                .to_owned(),
        };
        let at = Placement {
            parent: &parent,
            under_folder,
        };
        if parent != item.parent {
            self.remote.move_to(id, &at)?;
            self.report.pushed += 1;
        }
        let renamed = !same_title(&item.title, &title_now);
        if renamed {
            self.remote.rename(id, item.kind, &at, &title_now)?;
            self.report.pushed += 1;
        }
        if let Some(entry) = self.map.items.get_mut(id) {
            entry.parent = parent.clone();
            if renamed {
                entry.title = title_now;
            }
        }
        if item.kind == Kind::Folder {
            return Ok(());
        }
        let blob = &blobs[&item.path];
        if *blob == item.hash || item.pull_only {
            return Ok(());
        }
        let full = self.vault.join(&item.path);
        if has_markers(&full) {
            if !self.report.conflicts.contains(&item.path) {
                self.report.conflicts.push(item.path.clone());
            }
            return Ok(());
        }
        let text = std::fs::read_to_string(&full)?;
        let written = match self.remote.write(id, &at, &text) {
            Err(RemoteError::Gone(_)) => {
                // Gone there: the note goes up again as a new item.
                self.map.items.remove(id);
                return Ok(());
            }
            other => other?,
        };
        if let Some(entry) = self.map.items.get_mut(id) {
            entry.remote_hash = text_hash(written.text.as_deref().unwrap_or(&text));
            if let Some(edited) = written.edited {
                entry.edited = edited;
            }
            entry.seen = self.ctx.now.to_owned();
        }
        self.agreed.insert(id.to_owned());
        self.report.pushed += 1;
        Ok(())
    }

    /// Notes in the folder the map does not know: created on the service, parents first.
    fn push_new(&mut self, blobs: &BTreeMap<String, String>) -> Result<(), Stop> {
        let mapped: HashSet<String> = self.map.items.values().map(|i| i.path.clone()).collect();
        let mut new: Vec<String> = blobs
            .keys()
            .filter(|p| self.is_note(p) && !mapped.contains(*p))
            .cloned()
            .collect();
        new.sort_by_key(|p| (p.matches('/').count(), p.clone()));
        for path in new {
            if self.map.by_path(&path).is_some() {
                continue;
            }
            let full = self.vault.join(&path);
            if has_markers(&full) {
                continue;
            }
            let Some((parent, under_folder)) = self.ensure_dir(dir_of(&path))? else {
                continue;
            };
            let text = std::fs::read_to_string(&full)?;
            let title = title_of(&path, self.ext());
            let created = self.remote.create(
                &Placement {
                    parent: &parent,
                    under_folder,
                },
                &title,
                Kind::Note,
                &text,
            )?;
            self.map.items.insert(
                created.id.clone(),
                MapItem {
                    path: path.clone(),
                    kind: Kind::Note,
                    parent,
                    title,
                    edited: created.edited,
                    seen: self.ctx.now.to_owned(),
                    remote_hash: text_hash(&text),
                    ..MapItem::default()
                },
            );
            self.agreed.insert(created.id);
            self.report.pushed += 1;
        }
        Ok(())
    }

    /// The remote parent for vault folder `dir`, creating what is missing on the service: the
    /// note whose children folder it is (when that note is new too), or a folder item.
    /// `None` for a folder outside the connection's.
    fn ensure_dir(&mut self, dir: &str) -> Result<Option<(String, bool)>, Stop> {
        let (folder, ext) = (self.folder(), self.ext());
        if let Some(found) = self.map.parent_for_dir(dir, folder, ext) {
            return Ok(Some(found));
        }
        if !self.service.in_area(dir) {
            return Ok(None);
        }
        let Some((parent, under_folder)) = self.ensure_dir(dir_of(dir))? else {
            return Ok(None);
        };
        let note = format!("{dir}{ext}");
        let full_note = self.vault.join(&note);
        let at = Placement {
            parent: &parent,
            under_folder,
        };
        let title = dir.rsplit('/').next().unwrap_or(dir).to_owned();
        let (kind, path, text) = if full_note.is_file() && !has_markers(&full_note) {
            (Kind::Note, note, std::fs::read_to_string(&full_note)?)
        } else {
            (Kind::Folder, dir.to_owned(), String::new())
        };
        let created = self.remote.create(&at, &title, kind, &text)?;
        let is_folder = kind == Kind::Folder;
        self.map.items.insert(
            created.id.clone(),
            MapItem {
                path,
                kind,
                parent,
                title,
                edited: created.edited,
                seen: self.ctx.now.to_owned(),
                remote_hash: if is_folder {
                    String::new()
                } else {
                    text_hash(&text)
                },
                ..MapItem::default()
            },
        );
        if !is_folder {
            self.agreed.insert(created.id.clone());
        }
        self.report.pushed += 1;
        // A page HaryX makes is never a database: its children are plain pages.
        Ok(Some((created.id, false)))
    }

    /// Give every agreed item the blob its note now has.
    fn settle_hashes(&mut self) -> Result<(), GitError> {
        if self.agreed.is_empty() {
            return Ok(());
        }
        let blobs = self.blobs()?;
        for id in self.agreed.drain() {
            if let Some(item) = self.map.items.get_mut(&id)
                && let Some(blob) = blobs.get(&item.path)
            {
                item.hash = blob.clone();
            }
        }
        Ok(())
    }
}

/// Keep the items whose parent chain reaches the root (or a known item), parents first.
fn parents_first(map: &Map, listed: Vec<RemoteItem>) -> Vec<RemoteItem> {
    let mut known: HashSet<String> = map.items.keys().cloned().collect();
    known.insert(map.root.clone());
    let mut pending = listed;
    let mut ordered = Vec::new();
    loop {
        let (ready, rest): (Vec<_>, Vec<_>) =
            pending.into_iter().partition(|i| known.contains(&i.parent));
        if ready.is_empty() {
            break;
        }
        known.extend(ready.iter().map(|i| i.id.clone()));
        ordered.extend(ready);
        pending = rest;
    }
    ordered
}

/// Three-way merge with `git merge-file`; `(text, clean)`.
fn merge_file(
    git: &Git,
    ours: &Path,
    base: &str,
    theirs: &str,
    service: Service,
) -> Result<(String, bool), Stop> {
    let scratch = git.git_dir().join("haryx-merge");
    std::fs::create_dir_all(&scratch)?;
    let (base_file, theirs_file) = (scratch.join("base"), scratch.join("theirs"));
    std::fs::write(&base_file, base)?;
    std::fs::write(&theirs_file, theirs)?;
    let label = service.label();
    let out = git.run(&[
        "merge-file",
        "-p",
        "-L",
        "vault",
        "-L",
        "base",
        "-L",
        label,
        &ours.to_string_lossy(),
        &base_file.to_string_lossy(),
        &theirs_file.to_string_lossy(),
    ])?;
    let _ = std::fs::remove_dir_all(&scratch);
    match out.code {
        Some(0) => Ok((out.stdout, true)),
        Some(n) if n > 0 => Ok((out.stdout, false)),
        _ => Err(Stop::Git(GitError::Failed {
            args: "merge-file".into(),
            stderr: out.stderr,
        })),
    }
}

fn write_note(full: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = full.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(full, text)
}

fn remove_if_empty(dir: &Path) {
    if dir.is_dir() && std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none()) {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Commit the folder, the map and the connection's attachments, when anything changed.
fn commit(ctx: &StepContext<'_>, service: Service) -> Result<bool, GitError> {
    let attachments = format!("attachments/{}", service.as_str());
    let map = format!("{}/{}.json", super::MAP_DIR, service.as_str());
    // Separate adds: the vault-wide area's pathspecs exclude dot folders and attachments/.
    let specs = service.pathspecs();
    let specs: Vec<&str> = specs.iter().map(String::as_str).collect();
    ctx.git.ok(&[&["add", "-A", "--"][..], &specs].concat())?;
    ctx.git.ok(&["add", "-A", "--", &map])?;
    if ctx.git.dir.join(&attachments).exists() {
        ctx.git.ok(&["add", "-A", "--", &attachments])?;
    }
    if ctx.git.run(&["diff", "--cached", "--quiet"])?.success() {
        return Ok(false);
    }
    let message = format!("{}: {} {}", ctx.machine, service.as_str(), ctx.now);
    ctx.git.ok(&["commit", "-q", "-m", &message])?;
    Ok(true)
}

fn parse(ts: &str) -> Option<jiff::Timestamp> {
    ts.parse().ok()
}

/// `a` after `b`, as times when both parse, else as text.
fn later(a: &str, b: &str) -> bool {
    match (parse(a), parse(b)) {
        (Some(a), Some(b)) => a > b,
        _ => a > b,
    }
}

/// `at` missing or more than `hours` before `now`.
pub(crate) fn stale(at: Option<&str>, now: &str, hours: i64) -> bool {
    let (Some(at), Some(now)) = (at.and_then(parse), parse(now)) else {
        return true;
    };
    now.as_second() - at.as_second() >= hours * 3600
}

/// The read happened after the edit's minute closed, so an edit time equal to it means nothing new
/// (some services round edit times to the minute).
fn read_after_minute(edited: &str, seen: &str) -> bool {
    match (parse(edited), parse(seen)) {
        (Some(e), Some(s)) => s.as_second() >= e.as_second() + 60,
        _ => false,
    }
}

/// The vault name still says the remote title: the same once made safe, or with a ` (n)` a name
/// clash added.
fn same_title(title: &str, name: &str) -> bool {
    let stem = names::file_stem(title);
    name == stem
        || name
            .strip_prefix(stem.as_str())
            .and_then(|rest| rest.strip_prefix(" ("))
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// `notion` is `vault` as Notion stores it: without a first `# <title>` heading matching the page
/// title, and with code fence languages in Notion's short names.
fn same_but_for_notion(vault: &str, notion: &str, title: &str) -> bool {
    // Formatting Notion changes without changing the note: blank (or whitespace-only) lines,
    // `_emphasis_` written as `*emphasis*`, trailing spaces, the final newline.
    fn norm(text: &str) -> String {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| match l.trim_start().strip_prefix("```") {
                Some(lang) => format!("```{}", fence_lang(lang.trim())),
                None => l.trim_end().replace('_', "*"),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    let heading = format!("# {title}");
    let mine = vault.trim_start();
    let without = mine
        .strip_prefix(heading.as_str())
        .filter(|rest| rest.is_empty() || rest.starts_with('\n'))
        .unwrap_or(mine);
    norm(without) == norm(notion)
}

/// Notion's new text in the form the vault note had: its `# <title>` heading back on top, and
/// fence languages back to the long names the note used.
fn in_vault_form(vault: &str, notion: &str, title: &str) -> String {
    let heading = format!("# {title}");
    let had_heading = vault
        .trim_start()
        .strip_prefix(heading.as_str())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('\n'));
    let long: Vec<&str> = vault
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("```"))
        .map(str::trim)
        .filter(|lang| fence_lang(lang) != *lang)
        .collect();
    let body: String = notion
        .split_inclusive('\n')
        .map(|l| {
            let Some(lang) = l.trim_start().strip_prefix("```").map(str::trim) else {
                return l.to_owned();
            };
            match long.iter().find(|full| fence_lang(full) == lang) {
                Some(full) => l.replacen(lang, full, 1),
                None => l.to_owned(),
            }
        })
        .collect();
    let starts_with_heading = body.trim_start().starts_with(&format!("{heading}\n"));
    if had_heading && !starts_with_heading {
        format!("{heading}\n\n{}", body.trim_start())
    } else {
        body
    }
}

/// Fence language names Notion shortens.
fn fence_lang(lang: &str) -> &str {
    match lang {
        "rust" => "rs",
        "javascript" => "js",
        "typescript" => "ts",
        "python" => "py",
        "shell" | "bash" | "sh" => "bash",
        other => other,
    }
}

#[cfg(test)]
mod notion_form_tests {
    use super::same_but_for_notion;

    #[test]
    fn a_dropped_title_heading_and_short_fence_names_are_the_same_note() {
        let vault = "# Plan\n\nText\n\n```rust\nlet x = 1;\n```\n";
        let notion = "Text\n\n```rs\nlet x = 1;\n```";
        assert!(same_but_for_notion(vault, notion, "Plan"));
        assert!(!same_but_for_notion(vault, notion, "Other"));
        assert!(!same_but_for_notion(
            vault,
            "Text changed\n```rs\nlet x = 1;\n```",
            "Plan"
        ));
    }
}
