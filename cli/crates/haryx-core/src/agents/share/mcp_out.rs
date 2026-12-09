//! An MCP server moved between agents: read from the source's dialect into one [`Server`], written
//! in the target's own shape and merged into its file. JSON documents keep their key order and
//! every other key; Codex's TOML is edited in place (`toml_edit`), so comments and other blocks stay.
//! A JSON file with comments is never rewritten: the plan carries the block to paste instead.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{Action, Payload, SkipReason, Verb, expand, skip, unsharable};
use crate::agents::mcp::{self, Dialect};
use crate::agents::{AgentEnv, AgentId, Entry, Item, spec};
use crate::error::{Error, Result};
use crate::profile::apply::{Backup, CONFIG_LOCK_TIMEOUT};
use crate::profile::{ProfileEnv, inventory, walk};

/// Keys some agents use that the others cannot express; named in the plan when dropped.
const UNCARRIED: &[&str] = &[
    "bearer_token_env_var",
    "env_vars",
    "env_http_headers",
    "oauth",
    "auth",
    "authProviderType",
    "cwd",
    "envFile",
    "timeout",
    "timeoutSeconds",
    "startup_timeout_sec",
    "tool_timeout_sec",
    "tools",
    "enabledTools",
    "disabledTools",
];

/// The keys that say what a server runs, in any dialect: a replace takes these from the source and
/// keeps every other key of the target's entry.
const SHAPE_KEYS: &[&str] = &[
    "type",
    "command",
    "args",
    "env",
    "environment",
    "url",
    "httpUrl",
    "serverUrl",
    "headers",
    "http_headers",
    "enabled",
    "disabled",
];

/// One MCP server in no agent's dialect, values included.
#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    /// `stdio`, `http` or `sse`.
    pub transport: &'static str,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env: Map<String, Value>,
    pub url: Option<String>,
    pub headers: Map<String, Value>,
    pub enabled: Option<bool>,
    /// Source keys the target format has no place for.
    pub dropped: Vec<String>,
}

impl Server {
    pub fn from_value(v: &Value, dialect: Dialect) -> Server {
        let (command, args) = mcp::command_and_args(v);
        let (url, url_transport) = mcp::url_of(v, dialect);
        let transport = v
            .get("type")
            .and_then(Value::as_str)
            .and_then(mcp::transport_of)
            .or(command.as_ref().map(|_| "stdio"))
            .or(url_transport)
            .unwrap_or("stdio");
        let object = |keys: &[&str]| {
            keys.iter()
                .find_map(|k| v.get(*k).and_then(Value::as_object).cloned())
                .unwrap_or_default()
        };
        Server {
            transport,
            command,
            args,
            env: object(&["env", "environment"]),
            url,
            headers: object(&["headers", "http_headers"]),
            enabled: mcp::enabled(v),
            dropped: UNCARRIED
                .iter()
                .filter(|k| v.get(**k).is_some())
                .map(|k| (*k).to_owned())
                .collect(),
        }
    }

    /// The server in `agent`'s shape, or `None` when the agent cannot reach this transport.
    pub fn to_value(&self, agent: AgentId) -> Option<Value> {
        let stdio = self.transport == "stdio";
        let mut out = Map::new();
        let mut put = |k: &str, v: Value| {
            let empty = matches!(&v, Value::Array(a) if a.is_empty())
                || matches!(&v, Value::Object(o) if o.is_empty())
                || v.is_null();
            if !empty {
                out.insert(k.to_owned(), v);
            }
        };
        let args = json!(self.args);
        let env = Value::Object(self.env.clone());
        let headers = Value::Object(self.headers.clone());
        let url = json!(self.url);
        match (agent, stdio) {
            (AgentId::OpenCode, true) => {
                let command: Vec<String> = self
                    .command
                    .iter()
                    .cloned()
                    .chain(self.args.iter().cloned())
                    .collect();
                put("type", json!("local"));
                put("command", json!(command));
                put("environment", env);
            }
            (AgentId::OpenCode, false) => {
                put("type", json!("remote"));
                put("url", url);
                put("headers", headers);
            }
            (AgentId::Codex, false) if self.transport == "sse" => return None,
            (AgentId::Codex, false) => {
                put("url", url);
                put("http_headers", headers);
            }
            (AgentId::ClaudeCode | AgentId::Copilot, _) => {
                let kind = match (agent, self.transport) {
                    (AgentId::Copilot, "stdio") => "local",
                    (_, t) => t,
                };
                put("type", json!(kind));
                if stdio {
                    put("command", json!(self.command));
                    put("args", args);
                    put("env", env);
                } else {
                    put("url", url);
                    put("headers", headers);
                }
                if agent == AgentId::Copilot {
                    put("tools", json!(["*"]));
                }
            }
            (_, true) => {
                put("command", json!(self.command));
                put("args", args);
                put("env", env);
            }
            (AgentId::GeminiCli, false) => {
                let key = if self.transport == "sse" {
                    "url"
                } else {
                    "httpUrl"
                };
                put(key, url);
                put("headers", headers);
            }
            (AgentId::Antigravity | AgentId::Windsurf, false) => {
                put("serverUrl", url);
                put("headers", headers);
            }
            (_, false) => {
                put("url", url);
                put("headers", headers);
            }
        }
        match (agent, self.enabled) {
            (AgentId::Antigravity | AgentId::Cursor | AgentId::Windsurf, Some(false)) => {
                out.insert("disabled".into(), json!(true));
            }
            (_, Some(on)) if agent != AgentId::ClaudeCode && agent != AgentId::GeminiCli => {
                out.insert("enabled".into(), json!(on));
            }
            _ => {}
        }
        Some(Value::Object(out))
    }

    /// [`Self::to_value`] with every env and header value replaced by `${NAME}`.
    fn redacted(&self, agent: AgentId) -> Option<Value> {
        let blank = |m: &Map<String, Value>| {
            m.keys()
                .map(|k| (k.clone(), json!(format!("${{{k}}}"))))
                .collect()
        };
        Server {
            env: blank(&self.env),
            headers: blank(&self.headers),
            ..self.clone()
        }
        .to_value(agent)
    }
}

/// The file an agent's servers are added to, and the JSON path of its server map.
fn target(to: AgentId, env: &AgentEnv) -> (PathBuf, Dialect) {
    let files = spec::mcp_files(to, env);
    // OpenCode: the `.jsonc` file when only that one exists.
    let pick = files
        .iter()
        .find(|f| f.path.exists())
        .filter(|_| to == AgentId::OpenCode)
        .or(files.first());
    pick.map(|f| (f.path.clone(), f.dialect))
        .unwrap_or_else(|| (spec::home(to, env).join("mcp.json"), Dialect::Standard))
}

pub(super) fn plan(
    env: &AgentEnv,
    item: &Item,
    source: &Entry,
    to: AgentId,
    replacing: bool,
) -> Action {
    let (file, dialect) = target(to, env);
    let target_text = env.tilde(&file);
    let skip_with = |why| {
        skip(
            item.kind,
            &item.name,
            Some(source.agent),
            target_text.clone(),
            why,
        )
    };
    if let Some(why) = unsharable(source) {
        return skip_with(why);
    }
    let Some((raw, from_dialect)) = source_value(env, source, &item.name) else {
        return skip_with(SkipReason::NotFound);
    };
    let server = Server::from_value(&raw, from_dialect);
    let Some(_) = server.to_value(to) else {
        return skip_with(SkipReason::UnsupportedTransport);
    };
    let secret = inventory::has_plain_secret(&raw);
    if let Err(why) = writable(&file, dialect) {
        let mut action = skip_with(why);
        if why == SkipReason::FileHasComments {
            action.snippet = server
                .redacted(to)
                .and_then(|v| serde_json::to_string_pretty(&json!({ item.name.clone(): v })).ok());
        }
        return action;
    }
    let mut notes = Vec::new();
    if secret {
        notes.push(format!("holds a secret: written to {target_text}"));
    }
    if !server.dropped.is_empty() {
        notes.push(format!("not carried: {}", server.dropped.join(", ")));
    }
    if replacing {
        notes.push("replaces the entry there; settings only that copy has stay".to_owned());
    }
    Action {
        kind: item.kind,
        name: item.name.clone(),
        from: Some(source.agent),
        verb: if replacing { Verb::Replace } else { Verb::Add },
        target: target_text,
        secret,
        notes,
        skip: None,
        snippet: None,
        payload: Payload::Mcp {
            server: Box::new(server),
            file,
            to,
        },
    }
}

/// The source declaration, with the dialect of the file it is in.
fn source_value(env: &AgentEnv, source: &Entry, name: &str) -> Option<(Value, Dialect)> {
    let path = expand(env, &source.source);
    let dialect = spec::mcp_files(source.agent, env)
        .into_iter()
        .find(|f| f.path == path)?
        .dialect;
    let text = std::fs::read_to_string(&path).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let doc = mcp::parse(text, dialect).ok()?;
    mcp::servers(&doc, dialect)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| (v, dialect))
}

/// Whether HaryX can rewrite `file` without losing anything.
fn writable(file: &Path, dialect: Dialect) -> std::result::Result<(), SkipReason> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(()); // created
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if text.trim().is_empty() {
        return Ok(());
    }
    if dialect == Dialect::CodexToml {
        return text
            .parse::<toml_edit::DocumentMut>()
            .map(|_| ())
            .map_err(|_| SkipReason::TargetUnreadable);
    }
    match serde_json::from_str::<Value>(text) {
        Ok(_) => Ok(()),
        Err(_) if crate::agents::jsonc::parse(text).is_ok() => Err(SkipReason::FileHasComments),
        Err(_) => Err(SkipReason::TargetUnreadable),
    }
}

/// Merge the server into the target file, after backing the file up.
pub(super) fn write(
    profile_env: &ProfileEnv,
    server: &Server,
    name: &str,
    file: &Path,
    to: AgentId,
    backup: &mut Backup,
) -> Result<()> {
    let value = server
        .to_value(to)
        .ok_or_else(|| Error::General(format!("{} cannot reach {name}", to.name())))?;
    let _lock = if to == AgentId::ClaudeCode {
        Some(crate::claude_locks::claude_config_lock(
            &profile_env.path_env,
            Some(CONFIG_LOCK_TIMEOUT),
        )?)
    } else {
        None
    };
    backup.keep(file)?;
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t.strip_prefix('\u{feff}').unwrap_or(&t).to_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let updated = if to == AgentId::Codex {
        toml_with(&text, name, &value)?
    } else {
        json_with(&text, name, value, to)?
    };
    walk::write_file(file, updated.as_bytes())
}

/// The JSON document with `name` set in the agent's server map; everything else kept, in order.
fn json_with(text: &str, name: &str, value: Value, to: AgentId) -> Result<String> {
    let mut doc: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(text)?
    };
    let root = doc
        .as_object_mut()
        .ok_or_else(|| Error::Config("the file is not a JSON object".into()))?;
    let container = if to == AgentId::OpenCode {
        let mcp = root.entry("mcp").or_insert_with(|| json!({}));
        if mcp.get("servers").is_some_and(Value::is_object) {
            mcp.get_mut("servers").expect("checked")
        } else {
            mcp
        }
    } else {
        root.entry("mcpServers").or_insert_with(|| json!({}))
    };
    let map = container
        .as_object_mut()
        .ok_or_else(|| Error::Config("its server list is not a JSON object".into()))?;
    let merged = match (map.get(name), value) {
        // A replace keeps what only the target has (timeouts, tool lists); the keys that say what
        // the server runs come from the source.
        (Some(Value::Object(old)), Value::Object(new)) => {
            let mut kept: Map<String, Value> = old
                .iter()
                .filter(|(k, _)| !SHAPE_KEYS.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            kept.extend(new);
            Value::Object(kept)
        }
        (_, value) => value,
    };
    map.insert(name.to_owned(), merged);
    Ok(format!("{}\n", serde_json::to_string_pretty(&doc)?))
}

/// Codex's `config.toml` with `[mcp_servers.<name>]` set; comments and every other table kept.
fn toml_with(text: &str, name: &str, value: &Value) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| Error::Config(format!("config.toml: {e}")))?;
    let servers = doc
        .entry("mcp_servers")
        .or_insert_with(|| {
            let mut t = toml_edit::Table::new();
            t.set_implicit(true);
            toml_edit::Item::Table(t)
        })
        .as_table_mut()
        .ok_or_else(|| Error::Config("config.toml: mcp_servers is not a table".into()))?;
    // A replace edits the existing table: other keys, sub-tables and comments stay.
    if !servers.get(name).is_some_and(toml_edit::Item::is_table) {
        servers.insert(name, toml_edit::Item::Table(toml_edit::Table::new()));
    }
    let table = servers
        .get_mut(name)
        .and_then(toml_edit::Item::as_table_mut)
        .ok_or_else(|| Error::Config(format!("config.toml: mcp_servers.{name} is not a table")))?;
    for key in SHAPE_KEYS {
        table.remove(key);
    }
    for (k, v) in value.as_object().into_iter().flatten() {
        if let Some(item) = toml_value(v) {
            table.insert(k, toml_edit::value(item));
        }
    }
    Ok(doc.to_string())
}

/// A JSON value as a TOML value (objects become inline tables).
fn toml_value(v: &Value) -> Option<toml_edit::Value> {
    Some(match v {
        Value::String(s) => s.as_str().into(),
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.into(),
            None => n.as_f64()?.into(),
        },
        Value::Array(a) => {
            let mut arr = toml_edit::Array::new();
            a.iter().filter_map(toml_value).for_each(|x| arr.push(x));
            arr.into()
        }
        Value::Object(o) => {
            let mut t = toml_edit::InlineTable::new();
            for (k, x) in o {
                if let Some(x) = toml_value(x) {
                    t.insert(k, x);
                }
            }
            t.into()
        }
        Value::Null => return None,
    })
}

impl Server {
    /// HaryX's own form, the one a profile stores: no agent's dialect.
    pub fn to_neutral(&self) -> Value {
        json!({
            "transport": self.transport,
            "command": self.command,
            "args": self.args,
            "env": self.env,
            "url": self.url,
            "headers": self.headers,
            "enabled": self.enabled,
        })
    }

    pub fn from_neutral(v: &Value) -> Option<Server> {
        let transport = v
            .get("transport")
            .and_then(Value::as_str)
            .and_then(mcp::transport_of)?;
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let map = |k: &str| {
            v.get(k)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        };
        Some(Server {
            transport,
            command: text("command"),
            args: v
                .get("args")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            env: map("env"),
            url: text("url"),
            headers: map("headers"),
            enabled: v.get("enabled").and_then(Value::as_bool),
            dropped: Vec::new(),
        })
    }

    /// The program and its arguments, or the URL, as one line for a confirmation.
    pub fn command_line(&self) -> String {
        match (&self.command, &self.url) {
            (Some(c), _) => std::iter::once(c.as_str())
                .chain(self.args.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" "),
            (None, Some(u)) => u.clone(),
            (None, None) => String::new(),
        }
    }

    /// What it runs, for telling copies apart whatever their dialect: values of variables and
    /// headers are left out, so a redacted copy and the live one compare equal.
    pub fn print(&self) -> String {
        let mut env: Vec<&String> = self.env.keys().chain(self.headers.keys()).collect();
        env.sort();
        format!(
            "{}\n{} {}\n{}\n{:?}",
            self.transport,
            self.command.as_deref().unwrap_or(""),
            self.args.join(" "),
            self.url.as_deref().unwrap_or(""),
            env
        )
    }
}

/// Every server `agent` declares in its own files (not its plugins'), first copy of a name wins.
pub fn servers_of(agent: AgentId, env: &AgentEnv) -> Vec<(String, Server)> {
    let mut out: Vec<(String, Server)> = Vec::new();
    for file in spec::mcp_files(agent, env) {
        let Ok(text) = std::fs::read_to_string(&file.path) else {
            continue;
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let Ok(doc) = mcp::parse(text, file.dialect) else {
            continue;
        };
        for (name, value) in mcp::servers(&doc, file.dialect) {
            if !out.iter().any(|(n, _)| *n == name) {
                out.push((name, Server::from_value(&value, file.dialect)));
            }
        }
    }
    out
}

/// Whether `agent`'s server file can be rewritten without losing anything.
pub fn can_write(agent: AgentId, env: &AgentEnv) -> std::result::Result<(), SkipReason> {
    let (file, dialect) = target(agent, env);
    writable(&file, dialect)
}

/// Merge `server` into `agent`'s file as `name`, after backing the file up.
pub(crate) fn write_server(
    profile_env: &ProfileEnv,
    env: &AgentEnv,
    server: &Server,
    name: &str,
    agent: AgentId,
    backup: &mut Backup,
) -> Result<()> {
    let (file, _) = target(agent, env);
    write(profile_env, server, name, &file, agent, backup)
}
