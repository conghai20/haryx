//! Each agent's places, in its own order of precedence. Sources: the vendors' docs as of 2026-12-09
//! and the files on a real machine; see the table in `docs/agent-inventory-plan.md`.

use std::path::PathBuf;

use super::env::AgentEnv;
use super::mcp::{self, Dialect, McpFile};
use super::skills::{self, Root};
use super::{Found, plugins};
use crate::paths::HostOs;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AgentId {
    ClaudeCode,
    Codex,
    GeminiCli,
    Antigravity,
    OpenCode,
    Copilot,
    Cursor,
    Windsurf,
}

impl AgentId {
    pub const ALL: [AgentId; 8] = [
        AgentId::ClaudeCode,
        AgentId::Codex,
        AgentId::GeminiCli,
        AgentId::Antigravity,
        AgentId::OpenCode,
        AgentId::Copilot,
        AgentId::Cursor,
        AgentId::Windsurf,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AgentId::ClaudeCode => "claude-code",
            AgentId::Codex => "codex",
            AgentId::GeminiCli => "gemini-cli",
            AgentId::Antigravity => "antigravity",
            AgentId::OpenCode => "opencode",
            AgentId::Copilot => "copilot",
            AgentId::Cursor => "cursor",
            AgentId::Windsurf => "windsurf",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            AgentId::ClaudeCode => "Claude Code",
            AgentId::Codex => "Codex",
            AgentId::GeminiCli => "Gemini CLI",
            AgentId::Antigravity => "Antigravity",
            AgentId::OpenCode => "OpenCode",
            AgentId::Copilot => "GitHub Copilot",
            AgentId::Cursor => "Cursor",
            AgentId::Windsurf => "Windsurf",
        }
    }

    pub fn parse(text: &str) -> Option<AgentId> {
        AgentId::ALL.into_iter().find(|a| a.as_str() == text)
    }
}

/// Programs whose presence means the agent is installed.
pub fn binaries(id: AgentId) -> &'static [&'static str] {
    match id {
        AgentId::ClaudeCode => &["claude"],
        AgentId::Codex => &["codex"],
        AgentId::GeminiCli => &["gemini"],
        AgentId::Antigravity => &["agy", "antigravity"],
        AgentId::OpenCode => &["opencode"],
        AgentId::Copilot => &["copilot", "code"],
        AgentId::Cursor => &["cursor", "cursor-agent"],
        AgentId::Windsurf => &["windsurf", "devin"],
    }
}

/// Desktop apps whose presence means the agent is installed.
pub fn app_paths(id: AgentId, env: &AgentEnv) -> Vec<PathBuf> {
    let (mac, windows): (&str, &str) = match id {
        AgentId::Antigravity => ("Antigravity.app", "Antigravity/Antigravity.exe"),
        AgentId::Copilot => ("Visual Studio Code.app", "Microsoft VS Code/Code.exe"),
        AgentId::Cursor => ("Cursor.app", "cursor/Cursor.exe"),
        AgentId::Windsurf => ("Windsurf.app", "Windsurf/Windsurf.exe"),
        _ => return Vec::new(),
    };
    match env.os {
        HostOs::MacOs => env.app_dirs.iter().map(|d| d.join(mac)).collect(),
        HostOs::Windows => vec![env.local().join("Programs").join(windows)],
        _ => Vec::new(),
    }
}

/// The agent's home folder.
pub fn home(id: AgentId, env: &AgentEnv) -> PathBuf {
    match id {
        AgentId::ClaudeCode => env.claude_home.clone(),
        AgentId::Codex => env
            .codex_home
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| env.home.join(".codex")),
        AgentId::GeminiCli => gemini_dot(env),
        AgentId::Antigravity => env.home.join(".gemini").join("config"),
        AgentId::OpenCode => env.config_dir().join("opencode"),
        AgentId::Copilot => env
            .copilot_home
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| env.home.join(".copilot")),
        AgentId::Cursor => env.home.join(".cursor"),
        AgentId::Windsurf => match env.os {
            HostOs::Windows => env.roaming().join("devin"),
            _ => env.config_dir().join("devin"),
        },
    }
}

/// Gemini CLI's `.gemini`: inside `GEMINI_CLI_HOME` when set, else in the home folder.
fn gemini_dot(env: &AgentEnv) -> PathBuf {
    env.gemini_cli_home
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| env.home.clone())
        .join(".gemini")
}

/// Skill folders, first wins. Plugin skill folders are added by [`collect`].
pub fn skill_roots(id: AgentId, env: &AgentEnv) -> Vec<Root> {
    let h = home(id, env);
    let shared = || Root::shared(env.agents_skills());
    match id {
        AgentId::ClaudeCode => vec![Root::own(h.join("skills"))],
        AgentId::Codex => vec![
            Root::own(h.join("skills")),
            Root::builtin(h.join("skills").join(".system")),
            shared(),
        ],
        AgentId::GeminiCli => vec![shared(), Root::own(h.join("skills"))],
        AgentId::Antigravity => {
            let dot = env.home.join(".gemini");
            vec![
                Root::own(h.join("skills")),
                Root::own(dot.join("antigravity-cli").join("skills")),
                Root::shared(dot.join("skills")),
            ]
        }
        AgentId::OpenCode => vec![
            Root::own(h.join("skills")),
            Root::shared(env.claude_home.join("skills")),
            shared(),
        ],
        AgentId::Copilot | AgentId::Cursor => vec![Root::own(h.join("skills")), shared()],
        AgentId::Windsurf => vec![
            Root::own(h.join("skills")),
            Root::own(env.home.join(".codeium").join("windsurf").join("skills")),
            shared(),
        ],
    }
}

/// Files that declare MCP servers, first wins. Plugin MCP files are added by [`collect`].
pub fn mcp_files(id: AgentId, env: &AgentEnv) -> Vec<McpFile> {
    let h = home(id, env);
    match id {
        AgentId::ClaudeCode => vec![McpFile::own(env.claude_json.clone(), Dialect::Standard)],
        AgentId::Codex => vec![McpFile::own(h.join("config.toml"), Dialect::CodexToml)],
        AgentId::GeminiCli => vec![McpFile::own(h.join("settings.json"), Dialect::GeminiCli)],
        AgentId::Antigravity => vec![McpFile::own(h.join("mcp_config.json"), Dialect::Standard)],
        AgentId::OpenCode => vec![
            McpFile::own(h.join("opencode.json"), Dialect::OpenCode),
            McpFile::own(h.join("opencode.jsonc"), Dialect::OpenCode),
        ],
        AgentId::Copilot => vec![
            McpFile::own(h.join("mcp-config.json"), Dialect::Standard),
            McpFile::own(vscode_user(env).join("mcp.json"), Dialect::VsCode),
        ],
        AgentId::Cursor => vec![McpFile::own(h.join("mcp.json"), Dialect::Standard)],
        AgentId::Windsurf => vec![
            McpFile::own(h.join("mcp_config.json"), Dialect::Standard),
            McpFile::own(
                env.home
                    .join(".codeium")
                    .join("windsurf")
                    .join("mcp_config.json"),
                Dialect::Standard,
            ),
        ],
    }
}

/// VS Code's `User` settings folder.
fn vscode_user(env: &AgentEnv) -> PathBuf {
    let base = match env.os {
        HostOs::MacOs => env.home.join("Library").join("Application Support"),
        HostOs::Windows => env.roaming(),
        _ => env.config_dir(),
    };
    base.join("Code").join("User")
}

/// Every copy the agent can use, and the files that could not be read.
pub(crate) fn collect(
    id: AgentId,
    env: &AgentEnv,
    cache: &skills::HashCache,
) -> (Vec<Found>, Vec<String>) {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    let (plugin_copies, plugin_errors) = plugins::read(id, env);
    errors.extend(plugin_errors);

    let mut roots = skill_roots(id, env);
    let mut files = mcp_files(id, env);
    for p in plugin_copies
        .iter()
        .filter(|p| p.found.enabled != Some(false))
    {
        let Some(dir) = &p.dir else { continue };
        let via = format!("plugin:{}", p.found.name);
        roots.push(Root::new(dir.join("skills"), &via));
        files.extend(
            [".mcp.json", "mcp_config.json", "gemini-extension.json"]
                .into_iter()
                .map(|f| McpFile::new(dir.join(f), Dialect::Plugin, &via)),
        );
    }

    for root in &roots {
        match skills::scan(root, env, cache) {
            Ok(copies) => found.extend(copies),
            Err(e) => errors.push(format!("{}: {e}", env.tilde(&root.dir))),
        }
    }
    for file in &files {
        match mcp::read(file, env) {
            Ok(copies) => found.extend(copies),
            Err(e) => errors.push(format!("{}: {e}", env.tilde(&file.path))),
        }
    }
    found.extend(plugin_copies.into_iter().map(|p| p.found));
    (found, errors)
}
