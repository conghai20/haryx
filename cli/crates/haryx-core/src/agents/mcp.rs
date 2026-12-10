//! MCP server declarations in each agent's dialect, reduced to one shape. Values of env vars, headers
//! and tokens are never kept: only their names, and a hash over the parts that say what runs.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{Map, Value};

use super::env::AgentEnv;
use super::{Found, Kind, McpInfo, Status, jsonc};
use crate::profile::inventory;
use crate::profile::walk::sha256_hex;

/// How a file lays out its servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// `mcpServers`, a `url` is HTTP: Claude Code, Antigravity, Copilot CLI, Cursor, Windsurf.
    Standard,
    /// `mcpServers`, `url` is SSE and `httpUrl` is HTTP.
    GeminiCli,
    /// `mcp` (or `mcp.servers`), `type: local|remote`, `command` as an array.
    OpenCode,
    /// VS Code's `servers`.
    VsCode,
    /// Codex `config.toml`, `[mcp_servers.<name>]`.
    CodexToml,
    /// A plugin's own file: `mcpServers`, or the servers at the top level.
    Plugin,
}

/// A file that may declare servers, and how the agent reaches it.
#[derive(Clone, Debug)]
pub struct McpFile {
    pub path: PathBuf,
    pub dialect: Dialect,
    pub via: String,
}

impl McpFile {
    pub fn new(path: PathBuf, dialect: Dialect, via: &str) -> Self {
        McpFile {
            path,
            dialect,
            via: via.to_owned(),
        }
    }

    pub fn own(path: PathBuf, dialect: Dialect) -> Self {
        McpFile::new(path, dialect, "own")
    }
}

/// The servers `file` declares. A missing or empty file declares none; one that does not parse is an
/// error.
pub(crate) fn read(file: &McpFile, env: &AgentEnv) -> Result<Vec<Found>, String> {
    let text = match std::fs::read_to_string(&file.path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let doc = parse(text, file.dialect)?;
    let home = env.home.to_string_lossy().into_owned();
    Ok(servers(&doc, file.dialect)
        .into_iter()
        .map(|(name, value)| found(name, &value, file, env, &home))
        .collect())
}

pub(crate) fn parse(text: &str, dialect: Dialect) -> Result<Value, String> {
    if dialect == Dialect::CodexToml {
        let toml: toml::Value = toml::from_str(text).map_err(|e| e.to_string())?;
        return serde_json::to_value(toml).map_err(|e| e.to_string());
    }
    jsonc::parse(text).map_err(|e| e.to_string())
}

/// (name, declaration) pairs, in file order.
pub(crate) fn servers(doc: &Value, dialect: Dialect) -> Vec<(String, Value)> {
    let map: Option<&Map<String, Value>> = match dialect {
        Dialect::Standard | Dialect::GeminiCli => doc.get("mcpServers").and_then(Value::as_object),
        Dialect::VsCode => doc.get("servers").and_then(Value::as_object),
        Dialect::CodexToml => doc.get("mcp_servers").and_then(Value::as_object),
        Dialect::OpenCode => doc.get("mcp").and_then(|m| {
            m.get("servers")
                .and_then(Value::as_object)
                .or_else(|| m.as_object())
        }),
        Dialect::Plugin => doc
            .get("mcpServers")
            .and_then(Value::as_object)
            .or_else(|| doc.as_object()),
    };
    map.map(|m| {
        m.iter()
            .filter(|(_, v)| looks_like_server(v))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    })
    .unwrap_or_default()
}

fn looks_like_server(v: &Value) -> bool {
    ["command", "url", "httpUrl", "serverUrl", "type"]
        .iter()
        .any(|k| v.get(k).is_some())
}

fn found(name: String, value: &Value, file: &McpFile, env: &AgentEnv, home: &str) -> Found {
    let (info, args, url) = describe(value, file.dialect);
    let line = std::iter::once(info.command.clone().unwrap_or_default())
        .chain(args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ");
    let print = format!(
        "{}\n{}\n{}\n{}",
        info.transport,
        line.trim(),
        url.unwrap_or_default(),
        info.env_keys.join(",")
    );
    let status = if info.transport == "stdio"
        && info
            .command
            .as_deref()
            .is_some_and(|c| inventory::missing_program(c, home).is_some())
    {
        Status::Broken
    } else if inventory::has_plain_secret(value) {
        Status::Secret
    } else {
        Status::Ok
    };
    let info = McpInfo {
        command: info.command.map(|c| env.tilde(std::path::Path::new(&c))),
        ..info
    };
    Found {
        kind: Kind::Mcp,
        real: PathBuf::from(format!("{}#{name}", file.path.display())),
        hash: Some(format!("sha256:{}", sha256_hex(print.as_bytes()))),
        source: env.tilde(&file.path),
        via: file.via.clone(),
        status,
        enabled: enabled(value),
        mcp: Some(info),
        stats: None,
        name,
    }
}

/// The server's shape, its arguments and its URL (the last two only for the hash).
fn describe(v: &Value, dialect: Dialect) -> (McpInfo, Vec<String>, Option<String>) {
    let (command, args) = command_and_args(v);
    let (url, url_transport) = url_of(v, dialect);
    let transport = v
        .get("type")
        .and_then(Value::as_str)
        .and_then(transport_of)
        .or(command.as_ref().map(|_| "stdio"))
        .or(url_transport)
        .unwrap_or("stdio");
    let info = McpInfo {
        transport,
        host: url.as_deref().and_then(host_of),
        command,
        env_keys: env_keys(v),
    };
    (info, args, url)
}

pub(crate) fn transport_of(kind: &str) -> Option<&'static str> {
    match kind {
        "local" | "stdio" => Some("stdio"),
        "http" | "remote" | "streamable-http" | "streamableHttp" => Some("http"),
        "sse" => Some("sse"),
        _ => None,
    }
}

/// `command` as a string with `args`, or as an array (OpenCode).
pub(crate) fn command_and_args(v: &Value) -> (Option<String>, Vec<String>) {
    let strings = |a: &Vec<Value>| -> Vec<String> {
        a.iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    match v.get("command") {
        Some(Value::String(c)) => {
            let listed = v
                .get("args")
                .and_then(Value::as_array)
                .map(strings)
                .unwrap_or_default();
            // `"npx srv --token=…"`: only the program is shown; the rest counts as arguments.
            if std::path::Path::new(c).exists() {
                return (Some(c.clone()), listed);
            }
            let mut words = c.split_whitespace().map(str::to_owned);
            let program = words.next();
            (program, words.chain(listed).collect())
        }
        Some(Value::Array(a)) => {
            let mut all = strings(a).into_iter();
            (all.next(), all.collect())
        }
        _ => (None, Vec::new()),
    }
}

/// The server URL and the transport it implies in this dialect.
pub(crate) fn url_of(v: &Value, dialect: Dialect) -> (Option<String>, Option<&'static str>) {
    let get = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    if let Some(u) = get("httpUrl") {
        return (Some(u), Some("http"));
    }
    if let Some(u) = get("serverUrl") {
        return (Some(u), Some("http"));
    }
    match get("url") {
        Some(u) if dialect == Dialect::GeminiCli => (Some(u), Some("sse")),
        Some(u) => (Some(u), Some("http")),
        None => (None, None),
    }
}

/// `https://user@mcp.example.com:8443/path` → `mcp.example.com:8443`.
fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    (!host.is_empty()).then(|| host.to_owned())
}

/// Names of the variables and headers the server is given, never their values.
fn env_keys(v: &Value) -> Vec<String> {
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for field in [
        "env",
        "environment",
        "headers",
        "http_headers",
        "env_http_headers",
    ] {
        if let Some(map) = v.get(field).and_then(Value::as_object) {
            keys.extend(map.keys().cloned());
        }
    }
    if let Some(name) = v.get("bearer_token_env_var").and_then(Value::as_str) {
        keys.insert(name.to_owned());
    }
    if let Some(names) = v.get("env_vars").and_then(Value::as_array) {
        keys.extend(names.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    keys.into_iter().collect()
}

/// `disabled: true` (Antigravity, Cursor) or `enabled: false` (Codex, OpenCode) turn a server off.
pub(crate) fn enabled(v: &Value) -> Option<bool> {
    if v.get("disabled").and_then(Value::as_bool) == Some(true) {
        return Some(false);
    }
    v.get("enabled").and_then(Value::as_bool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gemini_url_is_sse_and_http_url_is_http() {
        let (a, _, _) = describe(&json!({"url": "https://x.dev/sse"}), Dialect::GeminiCli);
        assert_eq!(a.transport, "sse");
        let (b, _, _) = describe(&json!({"httpUrl": "https://x.dev/mcp"}), Dialect::GeminiCli);
        assert_eq!(b.transport, "http");
        let (c, _, _) = describe(&json!({"url": "https://x.dev/mcp"}), Dialect::Standard);
        assert_eq!(c.transport, "http");
    }

    #[test]
    fn opencode_command_array_splits_program_from_args() {
        let v =
            json!({"type": "local", "command": ["npx", "-y", "srv"], "environment": {"K": "v"}});
        let (info, args, _) = describe(&v, Dialect::OpenCode);
        assert_eq!(info.transport, "stdio");
        assert_eq!(info.command.as_deref(), Some("npx"));
        assert_eq!(args, vec!["-y", "srv"]);
        assert_eq!(info.env_keys, vec!["K"]);
    }

    #[test]
    fn keeps_names_of_secrets_never_values() {
        let v = json!({"url": "https://u:p@api.example.com:8443/mcp", "headers": {"Authorization": "Bearer abc"},
                       "bearer_token_env_var": "TOKEN"});
        let (info, _, _) = describe(&v, Dialect::Standard);
        assert_eq!(info.host.as_deref(), Some("api.example.com:8443"));
        assert_eq!(info.env_keys, vec!["Authorization", "TOKEN"]);
    }

    #[test]
    fn a_command_line_shows_only_its_program() {
        let v = json!({"command": "npx srv --token=sk-secret", "args": ["--x"]});
        let (info, args, _) = describe(&v, Dialect::Standard);
        assert_eq!(info.command.as_deref(), Some("npx"));
        assert_eq!(args, vec!["srv", "--token=sk-secret", "--x"]);
    }

    #[test]
    fn opencode_reads_mcp_or_mcp_servers() {
        let flat = json!({"mcp": {"a": {"type": "local", "command": ["x"]}}});
        let nested = json!({"mcp": {"servers": {"b": {"type": "remote", "url": "https://h"}}}});
        assert_eq!(servers(&flat, Dialect::OpenCode)[0].0, "a");
        assert_eq!(servers(&nested, Dialect::OpenCode)[0].0, "b");
    }

    #[test]
    fn disabled_and_enabled_flags() {
        assert_eq!(enabled(&json!({"disabled": true})), Some(false));
        assert_eq!(enabled(&json!({"enabled": true})), Some(true));
        assert_eq!(enabled(&json!({})), None);
    }
}
