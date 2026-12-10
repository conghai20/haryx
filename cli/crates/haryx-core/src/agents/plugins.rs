//! Plugins and extensions. They cannot move between agents, so they are only listed: name, where they
//! come from, and on/off when the agent records it in a file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::env::AgentEnv;
use super::spec::{self, AgentId};
use super::{Found, Kind, Status, jsonc};

/// A plugin, and its folder when its skills and MCP servers can be read from there.
pub(crate) struct PluginCopy {
    pub found: Found,
    pub dir: Option<PathBuf>,
}

/// The agent's plugins, and the files that could not be read.
pub(crate) fn read(id: AgentId, env: &AgentEnv) -> (Vec<PluginCopy>, Vec<String>) {
    let home = spec::home(id, env);
    let result = match id {
        AgentId::ClaudeCode => claude(&home, env),
        AgentId::Codex => codex(&home, env),
        AgentId::GeminiCli => Ok(folders(&home.join("extensions"), env, |_| None)),
        AgentId::Antigravity => antigravity(&home, env),
        AgentId::OpenCode => opencode(&home, env),
        AgentId::Copilot => Ok(by_marketplace(&home.join("installed-plugins"))),
        AgentId::Cursor | AgentId::Windsurf => Ok(Vec::new()),
    };
    match result {
        Ok(copies) => (copies, Vec::new()),
        Err(e) => (Vec::new(), vec![e]),
    }
}

fn copy(name: &str, source: String, enabled: Option<bool>, dir: Option<PathBuf>) -> PluginCopy {
    PluginCopy {
        found: Found {
            kind: Kind::Plugin,
            name: name.to_owned(),
            real: dir
                .clone()
                .unwrap_or_else(|| PathBuf::from(format!("plugin:{source}:{name}"))),
            hash: None,
            source,
            via: "own".into(),
            status: Status::Ok,
            enabled,
            mcp: None,
            stats: None,
        },
        dir,
    }
}

/// A JSON (or JSONC) file; `None` when missing or empty.
fn read_json(path: &Path, env: &AgentEnv) -> Result<Option<Value>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Ok(None),
        Ok(t) => jsonc::parse(&t)
            .map(Some)
            .map_err(|e| format!("{}: {e}", env.tilde(path))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", env.tilde(path))),
    }
}

/// `name@marketplace` split; a bare name has no marketplace.
fn split_id(id: &str) -> (&str, &str) {
    id.rsplit_once('@').unwrap_or((id, ""))
}

/// `plugins/installed_plugins.json`, on/off from `settings.json` `enabledPlugins`.
fn claude(home: &Path, env: &AgentEnv) -> Result<Vec<PluginCopy>, String> {
    let installed = read_json(&home.join("plugins").join("installed_plugins.json"), env)?;
    let settings = read_json(&home.join("settings.json"), env)?;
    let switches = settings
        .as_ref()
        .and_then(|s| s.get("enabledPlugins"))
        .and_then(Value::as_object);
    let Some(plugins) = installed
        .as_ref()
        .and_then(|d| d.get("plugins"))
        .and_then(Value::as_object)
    else {
        return Ok(Vec::new());
    };
    Ok(plugins
        .iter()
        .map(|(id, entries)| {
            let (name, marketplace) = split_id(id);
            let dir = entries
                .as_array()
                .and_then(|a| a.first())
                .and_then(|e| e.get("installPath"))
                .and_then(Value::as_str)
                .map(PathBuf::from);
            let on = switches.and_then(|s| s.get(id)).and_then(Value::as_bool);
            copy(name, marketplace.to_owned(), on, dir)
        })
        .collect())
}

/// `config.toml` `[plugins."name@marketplace"] enabled`, and the downloaded copies in
/// `plugins/cache/<marketplace>/<name>/<version>/`.
fn codex(home: &Path, env: &AgentEnv) -> Result<Vec<PluginCopy>, String> {
    let config_path = home.join("config.toml");
    let switches: BTreeMap<String, Option<bool>> = match std::fs::read_to_string(&config_path) {
        Ok(text) => {
            let doc: toml::Value = toml::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text))
                .map_err(|e| format!("{}: {e}", env.tilde(&config_path)))?;
            doc.get("plugins")
                .and_then(toml::Value::as_table)
                .map(|t| {
                    t.iter()
                        .map(|(id, v)| {
                            (id.clone(), v.get("enabled").and_then(toml::Value::as_bool))
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        Err(_) => BTreeMap::new(),
    };
    let mut copies: BTreeMap<String, PluginCopy> = BTreeMap::new();
    for marketplace in subdirs(&home.join("plugins").join("cache")) {
        let m = file_name(&marketplace);
        for plugin in subdirs(&marketplace) {
            let name = file_name(&plugin);
            let id = format!("{name}@{m}");
            let version = newest(subdirs(&plugin));
            let on = switches.get(&id).copied().flatten();
            copies.insert(id, copy(&name, m.clone(), on, version));
        }
    }
    for (id, on) in &switches {
        if !copies.contains_key(id) {
            let (name, m) = split_id(id);
            copies.insert(id.clone(), copy(name, m.to_owned(), *on, None));
        }
    }
    Ok(copies.into_values().collect())
}

/// `plugins/<name>/` under `~/.gemini/config`, on/off from `config.json` `plugins.<name>.enabled`.
fn antigravity(home: &Path, env: &AgentEnv) -> Result<Vec<PluginCopy>, String> {
    let config = read_json(&home.join("config.json"), env)?;
    let switch = |name: &str| {
        config
            .as_ref()
            .and_then(|c| c.get("plugins"))
            .and_then(|p| p.get(name))
            .and_then(|p| p.get("enabled"))
            .and_then(Value::as_bool)
    };
    Ok(folders(&home.join("plugins"), env, switch))
}

/// `plugin` in `opencode.json(c)` (npm names or local files), and the files in `plugins/`.
fn opencode(home: &Path, env: &AgentEnv) -> Result<Vec<PluginCopy>, String> {
    let mut copies: BTreeMap<String, PluginCopy> = BTreeMap::new();
    for file in ["opencode.json", "opencode.jsonc"] {
        let Some(doc) = read_json(&home.join(file), env)? else {
            continue;
        };
        let list = doc.get("plugin").or_else(|| doc.get("plugins"));
        for spec in list.and_then(Value::as_array).into_iter().flatten() {
            let text = spec
                .as_str()
                .or_else(|| spec.get("package").and_then(Value::as_str));
            let Some(text) = text else { continue };
            let (name, source) = opencode_plugin(text, home, env);
            copies
                .entry(name.clone())
                .or_insert_with(|| copy(&name, source, None, None));
        }
    }
    if let Ok(entries) = std::fs::read_dir(home.join("plugins")) {
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        for path in files {
            let name = stem(&path);
            copies
                .entry(name.clone())
                .or_insert_with(|| copy(&name, env.tilde(&path), None, None));
        }
    }
    Ok(copies.into_values().collect())
}

/// A local path (`./plugins/x.js`) is named by its file; an npm spec (`@scope/pkg@1.2`) by its package.
fn opencode_plugin(text: &str, home: &Path, env: &AgentEnv) -> (String, String) {
    if text.starts_with('.') || text.starts_with('/') || text.starts_with('~') {
        let path = if let Some(rest) = text.strip_prefix("~/") {
            env.home.join(rest)
        } else {
            home.join(text)
        };
        return (stem(&path), env.tilde(&path));
    }
    let package = match text.strip_prefix('@') {
        Some(scoped) => format!("@{}", scoped.split('@').next().unwrap_or(scoped)),
        None => text.split('@').next().unwrap_or(text).to_owned(),
    };
    (package, "npm".into())
}

/// One plugin per subfolder of `dir`.
fn folders(dir: &Path, env: &AgentEnv, switch: impl Fn(&str) -> Option<bool>) -> Vec<PluginCopy> {
    subdirs(dir)
        .into_iter()
        .map(|d| {
            let name = file_name(&d);
            copy(&name, env.tilde(&d), switch(&name), Some(d))
        })
        .collect()
}

/// `<dir>/<marketplace>/<plugin>/`.
fn by_marketplace(dir: &Path) -> Vec<PluginCopy> {
    subdirs(dir)
        .into_iter()
        .flat_map(|m| {
            let marketplace = file_name(&m);
            subdirs(&m)
                .into_iter()
                .map(|p| {
                    let name = file_name(&p);
                    copy(&name, marketplace.clone(), None, Some(p))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The most recently changed folder (a plugin's current version).
fn newest(dirs: Vec<PathBuf>) -> Option<PathBuf> {
    dirs.into_iter()
        .max_by_key(|d| std::fs::metadata(d).and_then(|m| m.modified()).ok())
}

/// Subfolders, sorted, without hidden ones.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && !file_name(p).starts_with('.'))
        .collect();
    dirs.sort();
    dirs
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
