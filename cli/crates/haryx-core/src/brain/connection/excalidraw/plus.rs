//! Excalidraw+ as a connection (REST API, public beta: https://plus.excalidraw.com/docs/api):
//! collections ⇄ folders under `excalidraw/`, scenes ⇄ `.excalidraw` files. Base
//! `https://api.excalidraw.com/api/v1`, `Authorization: Bearer <API key>`, 600 requests a minute.
//! Collection ids are the map's folders; a scene's `metadata.updated` is its edit time.

use std::time::Duration;

use serde_json::{Value, json};

use super::super::map::{Kind, Map};
use super::super::transport::{HttpTransport, Transport};
use super::super::{Content, Placement, Remote, RemoteError, RemoteItem, Service, Written};

pub const API: &str = "https://api.excalidraw.com/api/v1";
/// Where the user makes the API key (workspace settings).
pub const KEYS_URL: &str = "https://app.excalidraw.com";
const GAP: Duration = Duration::from_millis(110);
pub const TICK_BUDGET: usize = 200;
const PAGE: usize = 100;
const WHAT: &str = "Excalidraw+";
/// The id the map's root has: the workspace itself, above the collections.
pub const ROOT: &str = "workspace";

pub struct PlusRemote<T: Transport> {
    t: T,
}

impl PlusRemote<HttpTransport> {
    pub fn connect(key: &str) -> Self {
        PlusRemote::with(HttpTransport::new(API, key, Vec::new(), GAP, TICK_BUDGET))
    }
}

impl<T: Transport> PlusRemote<T> {
    pub fn with(t: T) -> Self {
        PlusRemote { t }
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

    /// Every item of an offset-paged list.
    fn all(&mut self, path: &str) -> Result<Vec<Value>, RemoteError> {
        let sep = if path.contains('?') { '&' } else { '?' };
        let mut out = Vec::new();
        for offset in (0..).step_by(PAGE) {
            let page = self.call(
                "GET",
                &format!("{path}{sep}offset={offset}&limit={PAGE}"),
                None,
            )?;
            out.extend(page["data"].as_array().cloned().unwrap_or_default());
            if page["hasNextPage"] != true {
                return Ok(out);
            }
        }
        unreachable!("the range is endless")
    }

    /// Check the key: an error when it is refused.
    pub fn check(&mut self) -> Result<(), RemoteError> {
        self.all("/collections").map(drop)
    }
}

fn str_of<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .find_map(|k| v.pointer(k).and_then(Value::as_str))
        .unwrap_or_default()
}

impl<T: Transport> Remote for PlusRemote<T> {
    fn service(&self) -> Service {
        Service::Excalidraw
    }

    fn changed(&mut self, _map: &Map, since: Option<&str>) -> Result<Vec<RemoteItem>, RemoteError> {
        let mut found = Vec::new();
        for c in self.all("/collections")? {
            found.push(RemoteItem {
                id: str_of(&c, &["/id"]).to_owned(),
                parent: ROOT.to_owned(),
                title: str_of(&c, &["/name", "/metadata/name"]).to_owned(),
                edited: str_of(&c, &["/updated", "/metadata/updated"]).to_owned(),
                kind: Kind::Folder,
            });
        }
        for s in self.all("/scenes")? {
            let edited = str_of(&s, &["/metadata/updated", "/updated"]).to_owned();
            if since.is_some_and(|since| edited.as_str() < since) {
                continue;
            }
            let parent = str_of(&s, &["/metadata/collection", "/collection"]);
            found.push(RemoteItem {
                id: str_of(&s, &["/id", "/metadata/id"]).to_owned(),
                parent: if parent.is_empty() { ROOT } else { parent }.to_owned(),
                title: str_of(&s, &["/metadata/name", "/name"]).to_owned(),
                edited,
                kind: Kind::Note,
            });
        }
        found.retain(|i| !i.id.is_empty());
        Ok(found)
    }

    fn read(&mut self, id: &str, _at: &Placement<'_>) -> Result<Content, RemoteError> {
        let scene = self.call("GET", &format!("/scenes/{id}/content"), None)?;
        Ok(Content {
            text: scene_text(scene)?,
            lossy: false,
        })
    }

    fn create(
        &mut self,
        at: &Placement<'_>,
        title: &str,
        kind: Kind,
        text: &str,
    ) -> Result<RemoteItem, RemoteError> {
        let created = match kind {
            Kind::Folder => self.call("POST", "/collections", Some(json!({ "name": title })))?,
            Kind::Note => {
                let collection = if at.parent == ROOT {
                    "private"
                } else {
                    at.parent
                };
                let scene = self.call(
                    "POST",
                    &format!("/collections/{collection}/scenes"),
                    Some(json!({ "name": title })),
                )?;
                let id = str_of(&scene, &["/id", "/metadata/id"]).to_owned();
                self.call(
                    "PUT",
                    &format!("/scenes/{id}/content"),
                    Some(scene_body(text)?),
                )?;
                scene
            }
        };
        Ok(RemoteItem {
            id: str_of(&created, &["/id", "/metadata/id"]).to_owned(),
            parent: at.parent.to_owned(),
            title: title.to_owned(),
            edited: str_of(&created, &["/metadata/updated", "/updated"]).to_owned(),
            kind,
        })
    }

    fn write(&mut self, id: &str, _at: &Placement<'_>, text: &str) -> Result<Written, RemoteError> {
        self.call(
            "PUT",
            &format!("/scenes/{id}/content"),
            Some(scene_body(text)?),
        )?;
        Ok(Written {
            edited: None,
            text: None,
        })
    }

    fn rename(
        &mut self,
        id: &str,
        kind: Kind,
        _at: &Placement<'_>,
        title: &str,
    ) -> Result<(), RemoteError> {
        let path = match kind {
            Kind::Folder => format!("/collections/{id}"),
            Kind::Note => format!("/scenes/{id}"),
        };
        self.call("PATCH", &path, Some(json!({ "name": title })))?;
        Ok(())
    }

    fn move_to(&mut self, id: &str, at: &Placement<'_>) -> Result<(), RemoteError> {
        let collection = if at.parent == ROOT {
            "private"
        } else {
            at.parent
        };
        self.call(
            "PATCH",
            &format!("/scenes/{id}"),
            Some(json!({ "collectionId": collection })),
        )?;
        Ok(())
    }

    /// Excalidraw+ has no trash: a deleted scene is gone there. git keeps the vault's copy.
    fn trash(&mut self, id: &str, kind: Kind) -> Result<(), RemoteError> {
        let path = match kind {
            Kind::Folder => format!("/collections/{id}"),
            Kind::Note => format!("/scenes/{id}"),
        };
        self.call("DELETE", &path, None)?;
        Ok(())
    }
}

/// The body `PUT /scenes/<id>/content` takes, from a `.excalidraw` file.
fn scene_body(text: &str) -> Result<Value, RemoteError> {
    let mut scene: Value = serde_json::from_str(text)
        .map_err(|e| RemoteError::Other(format!("not an Excalidraw scene: {e}")))?;
    if scene["type"] != "excalidraw" || !scene["elements"].is_array() {
        return Err(RemoteError::Other("not an Excalidraw scene".into()));
    }
    for (key, empty) in [
        ("appState", json!({})),
        ("files", json!({})),
        ("version", json!(2)),
    ] {
        if scene.get(key).is_none() {
            scene[key] = empty;
        }
    }
    if scene.get("source").is_none() {
        scene["source"] = Value::from("https://haryx.wecoap.com");
    }
    Ok(scene)
}

/// A `.excalidraw` file's text for a scene read from Excalidraw+.
fn scene_text(mut scene: Value) -> Result<String, RemoteError> {
    if let Some(o) = scene.as_object_mut() {
        o.remove("sceneVersion");
    }
    let mut text =
        serde_json::to_string_pretty(&scene).map_err(|e| RemoteError::Other(e.to_string()))?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::brain::connection::engine::{StepContext, step};
    use crate::brain::connection::transport::{CallError, Refusal};
    use crate::brain::git::Git;

    #[derive(Default)]
    struct FakePlus {
        /// id → (collection, name, updated, content).
        scenes: BTreeMap<String, (String, String, String, Value)>,
        clock: u32,
    }

    impl FakePlus {
        fn now(&mut self) -> String {
            self.clock += 1;
            format!("2026-12-14T09:{:02}:00.000Z", self.clock)
        }
    }

    fn scene(id: &str) -> Value {
        json!({"type": "excalidraw", "version": 2, "source": "x", "appState": {}, "files": {},
               "elements": [{"id": id, "type": "rectangle"}]})
    }

    impl Transport for FakePlus {
        fn call(
            &mut self,
            method: &str,
            path: &str,
            body: Option<&Value>,
        ) -> Result<Value, CallError> {
            let p: Vec<&str> = path.split('?').next().unwrap().split('/').skip(1).collect();
            match (method, p.as_slice()) {
                ("GET", ["collections"]) => Ok(json!({"data": [
                    {"id": "c1", "name": "Work", "updated": "2026-12-14T08:00:00.000Z"}],
                    "hasNextPage": false})),
                ("GET", ["scenes"]) => {
                    Ok(json!({"data": self.scenes.iter().map(|(id, (c, n, u, _))|
                    json!({"id": id, "metadata": {"name": n, "collection": c, "updated": u}}))
                    .collect::<Vec<_>>(), "hasNextPage": false}))
                }
                ("GET", ["scenes", id, "content"]) => {
                    let mut s = self.scenes[*id].3.clone();
                    s["sceneVersion"] = Value::from("7");
                    Ok(s)
                }
                ("PUT", ["scenes", id, "content"]) => {
                    let now = self.now();
                    let s = self.scenes.get_mut(*id).unwrap();
                    s.3 = body.unwrap().clone();
                    s.2 = now;
                    Ok(json!({}))
                }
                ("POST", ["collections", c, "scenes"]) => {
                    let id = format!("s{}", self.scenes.len() + 1);
                    let now = self.now();
                    let name = body.unwrap()["name"].as_str().unwrap().to_owned();
                    self.scenes
                        .insert(id.clone(), (c.to_string(), name, now.clone(), json!({})));
                    Ok(json!({"id": id, "metadata": {"updated": now}}))
                }
                _ => Err(CallError::Refused(Refusal {
                    status: 404,
                    code: "not_found".into(),
                    message: path.into(),
                })),
            }
        }

        fn download(&mut self, _url: &str) -> Result<Vec<u8>, CallError> {
            unreachable!()
        }
    }

    #[test]
    fn scenes_come_in_and_new_drawings_go_up() {
        let mut fake = FakePlus::default();
        fake.scenes.insert(
            "s0".into(),
            (
                "c1".into(),
                "Flow".into(),
                "2026-12-14T08:30:00.000Z".into(),
                scene("a"),
            ),
        );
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
        Map::new(ROOT, "Workspace", "mac")
            .save(&Service::Excalidraw.map_path(dir.path()))
            .unwrap();
        let mut remote = PlusRemote::with(fake);
        let ctx = StepContext {
            git: &git,
            machine: "mac",
            now: "2026-12-14T10:00:00Z",
        };
        let report = step(&mut remote, &ctx).unwrap();
        assert!(report.error.is_none(), "{report:?}");
        let text =
            std::fs::read_to_string(dir.path().join("excalidraw/Work/Flow.excalidraw")).unwrap();
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back["elements"][0]["id"], "a");
        assert!(back.get("sceneVersion").is_none());

        std::fs::write(
            dir.path().join("excalidraw/Work/Map.excalidraw"),
            scene("b").to_string(),
        )
        .unwrap();
        git.ok(&["add", "-A"]).unwrap();
        git.ok(&["commit", "-q", "-m", "new"]).unwrap();
        let ctx = StepContext {
            git: &git,
            machine: "mac",
            now: "2026-12-14T10:05:00Z",
        };
        step(&mut remote, &ctx).unwrap();
        let (c, name, _, content) = remote
            .t
            .scenes
            .values()
            .find(|s| s.1 == "Map")
            .unwrap()
            .clone();
        assert_eq!((c.as_str(), name.as_str()), ("c1", "Map"));
        assert_eq!(content["elements"][0]["id"], "b");
    }

    #[test]
    fn only_scenes_are_sent() {
        assert!(scene_body("{}").is_err());
        let body = scene_body(r#"{"type":"excalidraw","elements":[]}"#).unwrap();
        assert!(body["appState"].is_object() && body["files"].is_object());
    }
}
