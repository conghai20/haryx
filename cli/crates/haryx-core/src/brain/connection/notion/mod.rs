//! Notion as a connection: pages under one root page ⇄ notes under `notion/`, child pages as
//! folders, databases (data sources) as folders of rows with properties. Notion-Version
//! `2026-12-01`: pages are read and written as Notion-flavoured Markdown
//! (`GET`/`PATCH /v1/pages/<id>/markdown`), changes found with `POST /v1/search`.

pub mod files;
mod obsidian;
pub mod props;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Map as JsonMap, Value, json};

use super::map::{Kind, Map};
use super::transport::{HttpTransport, Transport};
use super::{Content, Placement, Remote, RemoteError, RemoteItem, Service, Written};
use crate::brain::config::SkippedFile;

pub const API: &str = "https://api.notion.com";
pub const VERSION: &str = "2026-12-01";
/// Where the user makes the internal integration HaryX connects with.
pub const INTEGRATIONS_URL: &str = "https://www.notion.so/profile/integrations";
/// Notion allows about three requests a second per integration on most plans.
const GAP: Duration = Duration::from_millis(350);
/// Requests one tick may make; a first import takes several ticks.
pub const TICK_BUDGET: usize = 150;
const WHAT: &str = "Notion";

pub struct NotionRemote<T: Transport> {
    t: T,
    root: String,
    vault: PathBuf,
    /// Data source id → its `properties` schema.
    schemas: HashMap<String, JsonMap<String, Value>>,
    data_sources: HashSet<String>,
    /// Files the reads could not copy into the vault.
    skipped: Vec<SkippedFile>,
}

impl NotionRemote<HttpTransport> {
    pub fn connect(token: &str, root: &str, vault: PathBuf) -> Self {
        NotionRemote::with(http(token, TICK_BUDGET), root, vault)
    }
}

/// The real transport with Notion's headers.
pub fn http(token: &str, budget: usize) -> HttpTransport {
    HttpTransport::new(
        API,
        token,
        vec![("notion-version", VERSION.to_owned())],
        GAP,
        budget,
    )
}

impl<T: Transport> NotionRemote<T> {
    pub fn with(t: T, root: &str, vault: PathBuf) -> Self {
        NotionRemote {
            t,
            root: dashed(root).unwrap_or_else(|| root.to_owned()),
            vault,
            schemas: HashMap::new(),
            data_sources: HashSet::new(),
            skipped: Vec::new(),
        }
    }

    fn call(
        &mut self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, RemoteError> {
        self.t
            .call(method, path, body.as_ref())
            .map_err(|e| e.into_error(WHAT))
    }

    /// Every page or data source edited since `since`, newest first, paged.
    fn search(&mut self, object: &str, since: Option<&str>) -> Result<Vec<Value>, RemoteError> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut body = json!({
                "filter": {"property": "object", "value": object},
                "sort": {"timestamp": "last_edited_time", "direction": "descending"},
                "page_size": 100,
            });
            if let Some(c) = &cursor {
                body["start_cursor"] = Value::from(c.as_str());
            }
            let page = self.call("POST", "/v1/search", Some(body))?;
            let mut older = false;
            for r in page["results"].as_array().into_iter().flatten() {
                let edited = r["last_edited_time"].as_str().unwrap_or_default();
                if since.is_some_and(|s| edited < s) {
                    older = true;
                    break;
                }
                out.push(r.clone());
            }
            cursor = page["next_cursor"].as_str().map(str::to_owned);
            if older || page["has_more"] != true || cursor.is_none() {
                return Ok(out);
            }
        }
    }

    fn schema(&mut self, data_source: &str) -> Result<JsonMap<String, Value>, RemoteError> {
        if let Some(s) = self.schemas.get(data_source) {
            return Ok(s.clone());
        }
        let ds = self.call("GET", &format!("/v1/data_sources/{data_source}"), None)?;
        let schema = ds["properties"].as_object().cloned().unwrap_or_default();
        self.schemas.insert(data_source.to_owned(), schema.clone());
        Ok(schema)
    }

    fn title_property(&mut self, at: &Placement<'_>) -> Result<String, RemoteError> {
        if !at.under_folder {
            return Ok("title".into());
        }
        Ok(self
            .schema(at.parent)?
            .iter()
            .find(|(_, p)| p["type"] == "title")
            .map_or_else(|| "Name".to_owned(), |(k, _)| k.clone()))
    }

    /// The root's title; an error when the token is refused or the root is not shared.
    pub fn check_root(&mut self) -> Result<String, RemoteError> {
        let root = self.root.clone();
        let page = self
            .call("GET", &format!("/v1/pages/{root}"), None)
            .map_err(|e| {
                match e {
                RemoteError::Gone(_) => RemoteError::Root(
                    "the root page was not found: share it with the integration (••• → Connections)"
                        .into(),
                ),
                other => other,
            }
            })?;
        Ok(page_title(&page))
    }
}

impl<T: Transport> Remote for NotionRemote<T> {
    fn take_skipped(&mut self) -> Vec<SkippedFile> {
        std::mem::take(&mut self.skipped)
    }

    fn service(&self) -> Service {
        Service::Notion
    }

    fn changed(&mut self, map: &Map, since: Option<&str>) -> Result<Vec<RemoteItem>, RemoteError> {
        // A full scan walks the tree: search is eventually consistent (a new page shows up late)
        // and a page missing from a full scan would be taken as deleted.
        if since.is_none() {
            return self.walk();
        }
        let mut found: Vec<RemoteItem> = Vec::new();
        for ds in self.search("data_source", since)? {
            let Some(id) = ds["id"].as_str().and_then(dashed) else {
                continue;
            };
            self.data_sources.insert(id.clone());
            let parent = ds["database_parent"]["page_id"]
                .as_str()
                .or(ds["parent"]["page_id"].as_str())
                .and_then(dashed)
                .unwrap_or_default();
            found.push(RemoteItem {
                id,
                parent,
                title: plain(&ds["title"]),
                edited: ds["last_edited_time"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                kind: Kind::Folder,
            });
        }
        for page in self.search("page", since)? {
            if page["in_trash"] == true || page["archived"] == true {
                continue;
            }
            let Some(id) = page["id"].as_str().and_then(dashed) else {
                continue;
            };
            let p = &page["parent"];
            let parent = p["page_id"]
                .as_str()
                .or(p["data_source_id"].as_str())
                .and_then(dashed)
                .unwrap_or_default();
            found.push(RemoteItem {
                id,
                parent,
                title: page_title(&page),
                edited: page["last_edited_time"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                kind: Kind::Note,
            });
        }
        Ok(under_root(&self.root, map, found))
    }

    fn read(&mut self, id: &str, at: &Placement<'_>) -> Result<Content, RemoteError> {
        let md = self.call("GET", &format!("/v1/pages/{id}/markdown"), None)?;
        let body = md["markdown"].as_str().unwrap_or_default();
        let unknown = md["unknown_block_ids"]
            .as_array()
            .is_some_and(|u| !u.is_empty());
        let restored = obsidian::restore(body);
        let (body, has_files) =
            files::localise(&mut self.t, &self.vault, &restored, &mut self.skipped);
        let mut text = String::new();
        if at.under_folder {
            let page = self.call("GET", &format!("/v1/pages/{id}"), None)?;
            text.push_str(&props::front_matter(
                page["properties"].as_object().unwrap_or(&JsonMap::new()),
            ));
        }
        text.push_str(&body);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        Ok(Content {
            text,
            // Files Notion hosts cannot be sent back as they came; a full replace would drop
            // what the Markdown could not hold.
            lossy: md["truncated"] == true || unknown || has_files,
        })
    }

    fn create(
        &mut self,
        at: &Placement<'_>,
        title: &str,
        _kind: Kind,
        text: &str,
    ) -> Result<RemoteItem, RemoteError> {
        let title_name = self.title_property(at)?;
        let (lines, body) = props::split(text);
        let mut properties = if at.under_folder {
            props::to_notion(&lines, &self.schema(at.parent)?)
        } else {
            JsonMap::new()
        };
        properties.insert(title_name, json!({ "title": rich(title) }));
        let parent = if at.under_folder {
            json!({"type": "data_source_id", "data_source_id": at.parent})
        } else {
            json!({"type": "page_id", "page_id": at.parent})
        };
        let body = if at.under_folder { body } else { text };
        let page = self.call(
            "POST",
            "/v1/pages",
            Some(json!({"parent": parent, "properties": properties, "markdown": body})),
        )?;
        Ok(RemoteItem {
            id: page["id"].as_str().and_then(dashed).unwrap_or_default(),
            parent: at.parent.to_owned(),
            title: title.to_owned(),
            edited: page["last_edited_time"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            kind: Kind::Note,
        })
    }

    fn write(&mut self, id: &str, at: &Placement<'_>, text: &str) -> Result<Written, RemoteError> {
        let (lines, body) = props::split(text);
        let (front, body) = if at.under_folder {
            let properties = props::to_notion(&lines, &self.schema(at.parent)?);
            if !properties.is_empty() {
                self.call(
                    "PATCH",
                    &format!("/v1/pages/{id}"),
                    Some(json!({ "properties": properties })),
                )?;
            }
            (&text[..text.len() - body.len()], body)
        } else {
            ("", text)
        };
        let md = self.call(
            "PATCH",
            &format!("/v1/pages/{id}/markdown"),
            Some(json!({
                "type": "replace_content",
                "replace_content": {"new_str": body, "allow_deleting_content": false},
            })),
        )?;
        let text = md["markdown"].as_str().map(|m| {
            let mut t = format!("{front}{m}");
            if !t.ends_with('\n') {
                t.push('\n');
            }
            t
        });
        Ok(Written { edited: None, text })
    }

    fn rename(
        &mut self,
        id: &str,
        _kind: Kind,
        at: &Placement<'_>,
        title: &str,
    ) -> Result<(), RemoteError> {
        if self.data_sources.contains(id) {
            self.call(
                "PATCH",
                &format!("/v1/data_sources/{id}"),
                Some(json!({ "title": rich(title) })),
            )?;
            return Ok(());
        }
        let name = self.title_property(at)?;
        self.call(
            "PATCH",
            &format!("/v1/pages/{id}"),
            Some(json!({"properties": { name: {"title": rich(title)} }})),
        )?;
        Ok(())
    }

    fn move_to(&mut self, id: &str, at: &Placement<'_>) -> Result<(), RemoteError> {
        if self.data_sources.contains(id) {
            return Err(RemoteError::Other(
                "a Notion database is moved in Notion, not by moving its folder".into(),
            ));
        }
        let parent = if at.under_folder {
            json!({"type": "data_source_id", "data_source_id": at.parent})
        } else {
            json!({"type": "page_id", "page_id": at.parent})
        };
        self.call(
            "POST",
            &format!("/v1/pages/{id}/move"),
            Some(json!({ "parent": parent })),
        )?;
        Ok(())
    }

    fn trash(&mut self, id: &str, _kind: Kind) -> Result<(), RemoteError> {
        let path = if self.data_sources.contains(id) {
            format!("/v1/data_sources/{id}")
        } else {
            format!("/v1/pages/{id}")
        };
        self.call("PATCH", &path, Some(json!({"in_trash": true})))?;
        Ok(())
    }
}

/// Keep the items whose parent chain reaches the root (or a mapped item), parents first known.
impl<T: Transport> NotionRemote<T> {
    /// Every page and database under the root, parents first, from the block tree.
    fn walk(&mut self) -> Result<Vec<RemoteItem>, RemoteError> {
        let mut found = Vec::new();
        let mut queue = vec![(self.root.clone(), false)];
        while let Some((parent, is_db)) = queue.pop() {
            let children = if is_db {
                self.rows(&parent)?
            } else {
                self.child_blocks(&parent)?
            };
            for item in children {
                match item.kind {
                    Kind::Folder => queue.push((item.id.clone(), true)),
                    Kind::Note => queue.push((item.id.clone(), false)),
                }
                found.push(item);
            }
        }
        Ok(found)
    }

    /// The child pages and databases among `page`'s blocks (databases as their data sources).
    fn child_blocks(&mut self, page_id: &str) -> Result<Vec<RemoteItem>, RemoteError> {
        let page = page_id;
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut path = format!("/v1/blocks/{page}/children?page_size=100");
            if let Some(c) = &cursor {
                path.push_str(&format!("&start_cursor={c}"));
            }
            let res = self.call("GET", &path, None)?;
            for b in res["results"].as_array().into_iter().flatten() {
                let Some(id) = b["id"].as_str().and_then(dashed) else {
                    continue;
                };
                match b["type"].as_str() {
                    Some("child_page") => {
                        let page = self.call("GET", &format!("/v1/pages/{id}"), None)?;
                        if page["in_trash"] == true || page["archived"] == true {
                            continue;
                        }
                        out.push(RemoteItem {
                            id,
                            parent: parent_of(&page, page_id),
                            title: page_title(&page),
                            edited: str_of(&page["last_edited_time"]),
                            kind: Kind::Note,
                        });
                    }
                    Some("child_database") => {
                        let db = self.call("GET", &format!("/v1/databases/{id}"), None)?;
                        for ds in db["data_sources"].as_array().into_iter().flatten() {
                            let Some(ds_id) = ds["id"].as_str().and_then(dashed) else {
                                continue;
                            };
                            self.data_sources.insert(ds_id.clone());
                            out.push(RemoteItem {
                                id: ds_id,
                                parent: page.to_owned(),
                                title: ds["name"]
                                    .as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| plain(&db["title"])),
                                edited: str_of(&db["last_edited_time"]),
                                kind: Kind::Folder,
                            });
                        }
                    }
                    _ => {}
                }
            }
            cursor = res["next_cursor"].as_str().map(str::to_owned);
            if res["has_more"] != true || cursor.is_none() {
                return Ok(out);
            }
        }
    }

    /// The rows of a data source.
    fn rows(&mut self, data_source: &str) -> Result<Vec<RemoteItem>, RemoteError> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut body = json!({"page_size": 100});
            if let Some(c) = &cursor {
                body["start_cursor"] = Value::from(c.as_str());
            }
            let res = self.call(
                "POST",
                &format!("/v1/data_sources/{data_source}/query"),
                Some(body),
            )?;
            for page in res["results"].as_array().into_iter().flatten() {
                if page["in_trash"] == true || page["archived"] == true {
                    continue;
                }
                let Some(id) = page["id"].as_str().and_then(dashed) else {
                    continue;
                };
                out.push(RemoteItem {
                    id,
                    parent: data_source.to_owned(),
                    title: page_title(page),
                    edited: str_of(&page["last_edited_time"]),
                    kind: Kind::Note,
                });
            }
            cursor = res["next_cursor"].as_str().map(str::to_owned);
            if res["has_more"] != true || cursor.is_none() {
                return Ok(out);
            }
        }
    }
}

/// A child page's parent: Notion's answer, else the page it was listed under.
fn parent_of(page: &Value, listed_under: &str) -> String {
    page["parent"]["page_id"]
        .as_str()
        .and_then(dashed)
        .unwrap_or_else(|| listed_under.to_owned())
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn under_root(root: &str, map: &Map, found: Vec<RemoteItem>) -> Vec<RemoteItem> {
    let mut known: HashSet<String> = map.items.keys().cloned().collect();
    known.insert(root.to_owned());
    let mut left = found;
    let mut kept = Vec::new();
    loop {
        let (now, rest): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|i: &RemoteItem| i.id != root && known.contains(&i.parent));
        if now.is_empty() {
            return kept;
        }
        known.extend(now.iter().map(|i| i.id.clone()));
        kept.extend(now);
        left = rest;
    }
}

fn page_title(page: &Value) -> String {
    page["properties"]
        .as_object()
        .and_then(|p| p.values().find(|v| v["type"] == "title"))
        .map(|t| plain(&t["title"]))
        .unwrap_or_default()
}

fn plain(rich: &Value) -> String {
    rich.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["plain_text"].as_str().or(r["text"]["content"].as_str()))
        .collect()
}

fn rich(text: &str) -> Value {
    json!([{"type": "text", "text": {"content": text}}])
}

/// A Notion id in its dashed form, from either form.
pub fn dashed(id: &str) -> Option<String> {
    let hex: String = id.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let h = hex.to_ascii_lowercase();
    Some(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}

/// The page id in a Notion link (`…/Title-<32 hex>?…`), or a bare id.
pub fn page_id(link: &str) -> Option<String> {
    let link = link.trim();
    if let Some(id) = dashed(link) {
        return Some(id);
    }
    let path = link.split(['?', '#']).next()?;
    let last = path.trim_end_matches('/').rsplit('/').next()?;
    let hex: String = last.chars().filter(|c| *c != '-').collect();
    dashed(hex.get(hex.len().checked_sub(32)?..)?)
}

#[cfg(test)]
mod live;
#[cfg(test)]
mod tests;
