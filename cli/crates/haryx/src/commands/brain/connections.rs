//! `haryx brain notion …`, `haryx brain excalidraw …`, `import` and `share`: the connections that
//! mirror Notion and an Excalidraw+ workspace into the vault, and excalidraw.com share links
//! (`.claude/plans/second-brain-connections-plan.md`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use haryx_core::PROG;
use haryx_core::brain::auth::TokenStore;
use haryx_core::brain::config::BrainState;
use haryx_core::brain::connection::excalidraw::{plus, share};
use haryx_core::brain::connection::{
    self, EXCALIDRAW_TOKEN_LABEL, Map, NOTION_TOKEN_LABEL, Remote, Service, StepContext, notion,
};
use haryx_core::brain::git::{Git, GitError};
use haryx_core::brain::status::{ConnectionInputs, ConnectionStatus, Connections};
use haryx_core::keychain::Security;
use haryx_core::machine;
use haryx_core::printer::{accent, dimmed, yellowed};
use haryx_core::settings::{load_brain_settings, set_setting, unset_setting};
use serde_json::json;

use super::{Ctx, Failure, fail, now_iso, ok_json, require_vault};
use crate::cli::{ConnectionName, ConnectionVerb};

const NOTION_INTEGRATIONS: &str = "https://www.notion.so/profile/integrations";

fn service(name: ConnectionName) -> Service {
    match name {
        ConnectionName::Notion => Service::Notion,
        ConnectionName::Excalidraw => Service::Excalidraw,
    }
}

fn setting(s: Service) -> &'static str {
    match s {
        Service::Notion => "brain.notionMachine",
        Service::Excalidraw => "brain.excalidrawMachine",
    }
}

fn runner(ctx: &Ctx, s: Service) -> Option<String> {
    let settings = load_brain_settings(&ctx.root);
    match s {
        Service::Notion => settings.notion_machine,
        Service::Excalidraw => settings.excalidraw_machine,
    }
}

pub(super) fn token_store(ctx: &Ctx, s: Service) -> TokenStore {
    let label = match s {
        Service::Notion => NOTION_TOKEN_LABEL,
        Service::Excalidraw => EXCALIDRAW_TOKEN_LABEL,
    };
    TokenStore::labelled(
        &ctx.root,
        &ctx.path_env,
        Arc::new(Security::system()),
        label,
    )
}

/// `connections` in the status: both services, read from the vault's maps.
pub(super) fn statuses(ctx: &Ctx, vault: Option<&Path>, state: &BrainState) -> Connections {
    let this = machine::default_name();
    let one = |s: Service| {
        haryx_core::brain::status::connection_status(
            vault,
            state,
            ConnectionInputs {
                service: s,
                machine: runner(ctx, s),
                this_machine: &this,
                has_token: token_store(ctx, s).get().is_some(),
            },
        )
    };
    Connections {
        notion: one(Service::Notion),
        excalidraw: one(Service::Excalidraw),
    }
}

pub(super) fn run(ctx: &Ctx, name: ConnectionName, verb: &ConnectionVerb) -> Result<(), Failure> {
    let s = service(name);
    match verb {
        ConnectionVerb::Connect { token_stdin, root } => {
            connect(ctx, s, *token_stdin, root.as_deref())
        }
        ConnectionVerb::Disconnect => disconnect(ctx, s),
        ConnectionVerb::RunHere => run_here(ctx, s),
        ConnectionVerb::Status => print_status(ctx, s),
    }
}

fn read_secret(s: Service) -> Result<String, Failure> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|e| fail("io", format!("cannot read stdin: {e}")))?;
    let token = text.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) || token.len() < 20 {
        return Err(fail(
            "refused",
            format!("that does not look like a {} token", s.label()),
        ));
    }
    Ok(token.to_owned())
}

fn remote_failure(e: connection::RemoteError) -> Failure {
    let code = match e {
        connection::RemoteError::Auth(_) => "auth",
        connection::RemoteError::Root(_) => "refused",
        _ => "network",
    };
    fail(code, e.to_string())
}

/// Folder notes in the vault (the first connect refuses a full vault folder and a full remote).
fn connect(ctx: &Ctx, s: Service, token_stdin: bool, root: Option<&str>) -> Result<(), Failure> {
    let vault = require_vault(&ctx.store.config())?;
    let store = token_store(ctx, s);
    let token = if token_stdin {
        read_secret(s)?
    } else {
        store.get().ok_or_else(|| match s {
            Service::Notion => fail(
                "auth",
                format!(
                    "give Notion's integration token on stdin: echo \"$TOKEN\" | {PROG} brain notion connect --token - --root <link>. Create one at {NOTION_INTEGRATIONS} (read, update and insert content)"
                ),
            ),
            Service::Excalidraw => fail(
                "auth",
                format!(
                    "give the Excalidraw+ API key on stdin: echo \"$KEY\" | {PROG} brain excalidraw connect --key -. Create one in Excalidraw+ under workspace settings"
                ),
            ),
        })?
    };
    let map_path = s.map_path(&vault);
    if Map::load(&map_path).is_some() {
        return Err(fail(
            "refused",
            format!(
                "{} is already connected; '{PROG} brain {} disconnect' first",
                s.label(),
                s.as_str()
            ),
        ));
    }
    // Both sides may already hold notes: the first sync brings them together, nothing is lost (the
    // same name on both sides keeps both, the second numbered).
    let (root_id, title) = match s {
        Service::Notion => {
            let link = root
                .ok_or_else(|| fail("refused", "give the root page's link with --root <link>"))?;
            let id = notion::page_id(link)
                .ok_or_else(|| fail("refused", "that is not a Notion page link"))?;
            let mut remote = notion::NotionRemote::connect(&token, &id, vault.clone());
            let title = remote.check_root().map_err(remote_failure)?;
            (id, title)
        }
        Service::Excalidraw => {
            let mut remote = plus::PlusRemote::connect(&token);
            remote.check().map_err(remote_failure)?;
            (plus::ROOT.to_owned(), "Excalidraw+".to_owned())
        }
    };
    store.set(&token)?;
    let this = machine::default_name();
    Map::new(&root_id, &title, &this)
        .save(&map_path)
        .map_err(|e| fail("io", format!("cannot write {}: {e}", map_path.display())))?;
    set_setting(&ctx.root, setting(s), &this)?;
    if ctx.json {
        ok_json(json!({"connected": s.as_str(), "root": title, "machine": this}));
    } else {
        println!(
            "Connected {} ({}). This machine syncs it; the first sync, starting now, brings both \
             sides together.",
            s.label(),
            accent(&title)
        );
    }
    Ok(())
}

fn disconnect(ctx: &Ctx, s: Service) -> Result<(), Failure> {
    let vault = require_vault(&ctx.store.config())?;
    let map_path = s.map_path(&vault);
    if map_path.exists() {
        std::fs::remove_file(&map_path)
            .map_err(|e| fail("io", format!("cannot remove {}: {e}", map_path.display())))?;
    }
    let _ = unset_setting(&ctx.root, setting(s));
    token_store(ctx, s).clear();
    ctx.store.update_state(|st| {
        st.connections.remove(s.as_str());
    })?;
    if ctx.json {
        ok_json(json!({"disconnected": s.as_str()}));
    } else {
        println!(
            "{} is no longer synced. The notes in {} and the {} side are both kept.",
            s.label(),
            s.area(),
            s.label()
        );
    }
    Ok(())
}

fn run_here(ctx: &Ctx, s: Service) -> Result<(), Failure> {
    let vault = require_vault(&ctx.store.config())?;
    if Map::load(&s.map_path(&vault)).is_none() {
        return Err(fail("refused", format!("{} is not connected", s.label())));
    }
    if token_store(ctx, s).get().is_none() {
        return Err(fail(
            "auth",
            format!(
                "this machine has no {} token yet: turn on HaryX sync, or connect again here",
                s.label()
            ),
        ));
    }
    let this = machine::default_name();
    set_setting(&ctx.root, setting(s), &this)?;
    if ctx.json {
        ok_json(json!({"machine": this}));
    } else {
        println!("This machine syncs {} from now on.", s.label());
    }
    Ok(())
}

fn print_status(ctx: &Ctx, s: Service) -> Result<(), Failure> {
    let config = ctx.store.config();
    let vault = config.path.as_deref().filter(|p| p.join(".git").is_dir());
    let all = statuses(ctx, vault, &ctx.store.state());
    let one = match s {
        Service::Notion => all.notion,
        Service::Excalidraw => all.excalidraw,
    };
    if ctx.json {
        println!("{}", serde_json::to_string(&one).unwrap_or_default());
        return Ok(());
    }
    print_one(s, &one);
    Ok(())
}

pub(super) fn print_one(s: Service, c: &ConnectionStatus) {
    if !c.connected {
        println!(
            "{}: {}",
            s.label(),
            dimmed(&format!(
                "not connected ('{PROG} brain {} connect')",
                s.as_str()
            ))
        );
        return;
    }
    let state = match c.state.as_str() {
        "error" => yellowed("error"),
        "synced" => accent("synced"),
        other => other.to_owned(),
    };
    println!(
        "{}: {} — {} ({} notes), synced by {}",
        s.label(),
        state,
        c.root.as_deref().unwrap_or("?"),
        c.pages,
        c.machine.as_deref().unwrap_or("no machine")
    );
    if let Some(e) = &c.error {
        println!("  {}", yellowed(e));
    }
    if !c.pull_only.is_empty() {
        println!(
            "  {}",
            dimmed(&format!(
                "{} notes come from {} but are not sent back:",
                c.pull_only.len(),
                s.label()
            ))
        );
        for p in c.pull_only.iter().take(10) {
            println!("    {p}");
        }
    }
}

/// The connections' step for one sync tick: each connection this machine runs, with its token.
/// Its outcome is kept in `state.json` for the status.
pub(super) fn step_all(ctx: &Ctx, git: &Git) -> Result<bool, GitError> {
    let this = machine::default_name();
    let now = now_iso();
    let mut committed = false;
    for s in [Service::Notion, Service::Excalidraw] {
        let Some(map) = Map::load(&s.map_path(&git.dir)) else {
            continue;
        };
        if runner(ctx, s).as_deref() != Some(this.as_str()) {
            continue;
        }
        let Some(token) = token_store(ctx, s).get() else {
            continue;
        };
        let mut remote: Box<dyn Remote> = match s {
            Service::Notion => Box::new(notion::NotionRemote::connect(
                &token,
                &map.root,
                git.dir.clone(),
            )),
            Service::Excalidraw => Box::new(plus::PlusRemote::connect(&token)),
        };
        let report = connection::step(
            remote.as_mut(),
            &StepContext {
                git,
                machine: &this,
                now: &now,
            },
        )?;
        committed |= report.committed;
        let error = report.error.as_ref().map(ToString::to_string);
        let _ = ctx.store.update_state(|st| {
            let entry = st.connections.entry(s.as_str().to_owned()).or_default();
            entry.last_sync_at = Some(now.clone());
            entry.error = error;
        });
    }
    Ok(committed)
}

/// `haryx brain import <link>`: an excalidraw.com drawing into `drawings/`.
pub(super) fn import(ctx: &Ctx, link: &str, name: Option<&str>) -> Result<(), Failure> {
    let vault = require_vault(&ctx.store.config())?;
    let (id, _) = share::parse_link(link).map_err(|e| fail("refused", e.to_string()))?;
    let scene = share::import(link).map_err(|e| fail("network", e.to_string()))?;
    let stem = connection::names::file_stem(name.unwrap_or(&id));
    let dir = vault.join("drawings");
    std::fs::create_dir_all(&dir)
        .map_err(|e| fail("io", format!("cannot create {}: {e}", dir.display())))?;
    let rel =
        connection::names::unique("drawings", &stem, ".excalidraw", |p| vault.join(p).exists());
    let full = vault.join(&rel);
    std::fs::write(&full, scene)
        .map_err(|e| fail("io", format!("cannot write {}: {e}", full.display())))?;
    if ctx.json {
        ok_json(json!({"path": rel}));
    } else {
        println!("Saved {rel}. It goes to your other machines with the next sync.");
    }
    Ok(())
}

/// `haryx brain share <drawing>`: a new excalidraw.com share link for a vault drawing.
pub(super) fn share_drawing(ctx: &Ctx, path: &Path) -> Result<(), Failure> {
    let vault = require_vault(&ctx.store.config())?;
    let full: PathBuf = if path.is_absolute() || path.exists() {
        path.to_path_buf()
    } else {
        vault.join(path)
    };
    if !full.to_string_lossy().ends_with(".excalidraw") {
        return Err(fail(
            "refused",
            "share takes a plain .excalidraw drawing (open an .excalidraw.md one in Obsidian and export it)",
        ));
    }
    let scene = std::fs::read_to_string(&full)
        .map_err(|e| fail("io", format!("cannot read {}: {e}", full.display())))?;
    let link = share::share(&scene).map_err(|e| fail("network", e.to_string()))?;
    if ctx.json {
        ok_json(json!({"link": link}));
    } else {
        println!("{link}");
        println!(
            "{}",
            dimmed("Anyone with the link can open the drawing; the key never leaves the link.")
        );
    }
    Ok(())
}
