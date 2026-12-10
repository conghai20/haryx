//! A fixture home laid out like a real machine (2026-12-09), secrets replaced.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::*;
use crate::paths::PathEnv;

pub(crate) fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub(crate) fn skill(dir: &Path, body: &str) {
    write(&dir.join("SKILL.md"), body);
}

/// A program `name` in `bin` that `spawn::resolve` accepts.
pub(crate) fn exe(bin: &Path, name: &str) {
    let file = if cfg!(windows) {
        bin.join(format!("{name}.exe"))
    } else {
        bin.join(name)
    };
    write(&file, "#!/bin/sh\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

pub(crate) struct Fixture {
    pub _tmp: TempDir,
    pub home: PathBuf,
    pub env: AgentEnv,
}

pub(crate) fn fixture(programs: &[&str]) -> Fixture {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().to_path_buf();
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for p in programs {
        exe(&bin, p);
    }
    let mut env = AgentEnv::with_path_env(&PathEnv::with_home(&home));
    env.path_var = Some(bin.into_os_string());
    Fixture {
        _tmp: tmp,
        home,
        env,
    }
}

const GITHUB: &str = r#""github": {"command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"],
    "env": {"GITHUB_TOKEN": "ghp_abcdefghijklmnopqrstuvwxyz0123456789AB"}}"#;

/// Claude Code, Codex and Antigravity, as on the owner's machine.
pub(crate) fn machine() -> Fixture {
    let f = fixture(&["claude", "codex", "agy"]);
    let h = &f.home;
    skill(&h.join(".agents/skills/archify"), "archify");
    skill(&h.join(".agents/skills/review"), "shared review");
    write(
        &h.join(".agents/.skill-lock.json"),
        r#"{"version": 3, "skills": {"archify": {"source": "tt-a1i/archify"}}}"#,
    );
    skill(&h.join(".claude/skills/review"), "claude review");
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        h.join(".agents/skills/archify"),
        h.join(".claude/skills/archify"),
    )
    .unwrap();
    write(
        &h.join(".claude.json"),
        &format!(
            r#"{{"mcpServers": {{{GITHUB}, "local-db": {{"command": "/nonexistent/db-mcp"}}}}}}"#
        ),
    );
    let plugin = h.join(".claude/plugins/cache/thedotmack/claude-mem/1.0");
    skill(&plugin.join("skills/mem-search"), "mem");
    write(
        &plugin.join(".mcp.json"),
        r#"{"mcpServers": {"mcp-search": {"type": "stdio", "command": "node"}}}"#,
    );
    write(
        &h.join(".claude/plugins/installed_plugins.json"),
        &format!(
            r#"{{"version": 2, "plugins": {{"claude-mem@thedotmack": [{{"installPath": {:?}}}]}}}}"#,
            plugin.to_string_lossy()
        ),
    );
    write(
        &h.join(".claude/settings.json"),
        r#"{"enabledPlugins": {"claude-mem@thedotmack": true}}"#,
    );

    skill(&h.join(".codex/skills/review"), "codex review");
    skill(&h.join(".codex/skills/.system/skill-creator"), "builtin");
    write(
        &h.join(".codex/config.toml"),
        r#"
[mcp_servers.github]
command = "npx"
args = ["-y", "@modelcontextprotocol/server-github"]
env_vars = ["GITHUB_TOKEN"]

[mcp_servers.linear]
url = "https://mcp.linear.app/mcp"

[plugins."claude-mem@claude-mem-local"]
enabled = true
"#,
    );
    std::fs::create_dir_all(h.join(".codex/plugins/cache/claude-mem-local/claude-mem/2.0"))
        .unwrap();

    write(&h.join(".gemini/config/mcp_config.json"), "{");
    write(&h.join(".gemini/config/plugins/swarm/plugin.json"), "{}");
    write(
        &h.join(".gemini/config/config.json"),
        r#"{"plugins": {"swarm": {"enabled": false}}}"#,
    );
    f
}

pub(crate) fn item<'a>(inv: &'a Inventory, kind: Kind, name: &str) -> &'a Item {
    inv.items
        .iter()
        .find(|i| i.kind == kind && i.name == name)
        .unwrap_or_else(|| panic!("no {} {name}", kind.as_str()))
}

#[test]
fn lists_only_installed_agents() {
    let inv = read(&machine().env);
    assert_eq!(
        inv.installed(),
        vec![AgentId::ClaudeCode, AgentId::Codex, AgentId::Antigravity]
    );
    assert!(inv.not_installed.contains(&AgentId::GeminiCli));
    assert!(inv.not_installed.contains(&AgentId::Cursor));
}

#[cfg(unix)]
#[test]
fn a_linked_skill_is_one_copy_at_its_real_place() {
    let inv = read(&machine().env);
    let archify = item(&inv, Kind::Skill, "archify");
    let claude = archify.entry(AgentId::ClaudeCode).unwrap();
    let codex = archify.entry(AgentId::Codex).unwrap();
    assert_eq!(claude.source, "~/.agents/skills/archify");
    assert_eq!(claude.via, "own");
    assert_eq!(codex.via, "shared");
    assert_eq!(claude.hash, codex.hash);
    assert_eq!(archify.origin.as_deref(), Some("tt-a1i/archify"));
    assert!(archify.shadowed.is_empty());
    // Antigravity does not read ~/.agents/skills.
    assert!(archify.entry(AgentId::Antigravity).is_none());
    assert!(archify.has_gap(&inv.installed()));
}

#[test]
fn the_first_copy_wins_and_a_different_later_one_is_shadowed() {
    let inv = read(&machine().env);
    let review = item(&inv, Kind::Skill, "review");
    let claude = review.entry(AgentId::ClaudeCode).unwrap();
    let codex = review.entry(AgentId::Codex).unwrap();
    assert_eq!(codex.source, "~/.codex/skills/review");
    assert_ne!(claude.hash, codex.hash);
    assert_eq!(
        review.shadowed,
        vec![Shadowed {
            agent: AgentId::Codex,
            source: "~/.agents/skills/review".into()
        }]
    );
}

#[test]
fn a_skill_copy_carries_its_size_and_newest_file_and_a_server_does_not() {
    let inv = read(&machine().env);
    let review = item(&inv, Kind::Skill, "review");
    let codex = review.entry(AgentId::Codex).unwrap().stats.unwrap();
    assert_eq!(codex.bytes, "codex review".len() as u64);
    assert!(
        codex.modified.is_some_and(|t| t > 1_700_000_000),
        "a real modification time"
    );
    let github = item(&inv, Kind::Mcp, "github");
    assert!(github.entry(AgentId::ClaudeCode).unwrap().stats.is_none());
}

#[test]
fn builtin_and_plugin_skills_say_how_they_arrive() {
    let inv = read(&machine().env);
    let creator = item(&inv, Kind::Skill, "skill-creator");
    assert_eq!(creator.entry(AgentId::Codex).unwrap().via, "builtin");
    let mem = item(&inv, Kind::Skill, "mem-search");
    assert_eq!(
        mem.entry(AgentId::ClaudeCode).unwrap().via,
        "plugin:claude-mem"
    );
}

#[test]
fn mcp_servers_compare_across_dialects_without_their_secrets() {
    let inv = read(&machine().env);
    let github = item(&inv, Kind::Mcp, "github");
    let claude = github.entry(AgentId::ClaudeCode).unwrap();
    let codex = github.entry(AgentId::Codex).unwrap();
    assert_eq!(claude.status, Status::Secret);
    assert_eq!(codex.status, Status::Ok);
    assert_eq!(claude.hash, codex.hash, "same server in JSON and TOML");
    let info = claude.mcp.as_ref().unwrap();
    assert_eq!(info.command.as_deref(), Some("npx"));
    assert_eq!(info.env_keys, vec!["GITHUB_TOKEN"]);
    assert_eq!(claude.source, "~/.claude.json");

    let local = item(&inv, Kind::Mcp, "local-db");
    assert_eq!(
        local.entry(AgentId::ClaudeCode).unwrap().status,
        Status::Broken
    );
    let linear = item(&inv, Kind::Mcp, "linear")
        .entry(AgentId::Codex)
        .unwrap();
    let info = linear.mcp.as_ref().unwrap();
    assert_eq!(
        (info.transport, info.host.as_deref()),
        ("http", Some("mcp.linear.app"))
    );
    let search = item(&inv, Kind::Mcp, "mcp-search");
    assert_eq!(
        search.entry(AgentId::ClaudeCode).unwrap().via,
        "plugin:claude-mem"
    );
}

#[test]
fn plugins_are_matched_by_name_across_marketplaces() {
    let inv = read(&machine().env);
    let mem = item(&inv, Kind::Plugin, "claude-mem");
    let claude = mem.entry(AgentId::ClaudeCode).unwrap();
    let codex = mem.entry(AgentId::Codex).unwrap();
    assert_eq!(
        (claude.source.as_str(), claude.enabled),
        ("thedotmack", Some(true))
    );
    assert_eq!(
        (codex.source.as_str(), codex.enabled),
        ("claude-mem-local", Some(true))
    );
    let swarm = item(&inv, Kind::Plugin, "swarm");
    assert_eq!(
        swarm.entry(AgentId::Antigravity).unwrap().enabled,
        Some(false)
    );
}

#[test]
fn an_unreadable_file_marks_its_agent_and_keeps_the_rest() {
    let inv = read(&machine().env);
    let agy = inv
        .agents
        .iter()
        .find(|a| a.id == AgentId::Antigravity)
        .unwrap();
    assert!(agy.error.as_deref().unwrap().contains("mcp_config.json"));
    assert_eq!(agy.home, "~/.gemini/config");
    let claude = inv
        .agents
        .iter()
        .find(|a| a.id == AgentId::ClaudeCode)
        .unwrap();
    assert_eq!(claude.error, None);
}

#[test]
fn an_empty_file_declares_nothing() {
    let f = fixture(&["agy"]);
    write(&f.home.join(".gemini/config/mcp_config.json"), "");
    let inv = read(&f.env);
    assert_eq!(inv.agents[0].error, None);
    assert!(inv.items.is_empty());
}

#[test]
fn opencode_reads_jsonc_and_claude_skills() {
    let f = fixture(&["opencode"]);
    skill(&f.home.join(".claude/skills/review"), "claude review");
    write(
        &f.home.join(".config/opencode/opencode.jsonc"),
        r#"// user config
{
  "plugin": ["./plugins/claude-mem.js", "@acme/opencode-tools@1.2.0"],
  "mcp": {"caveman": {"type": "local", "command": ["node", "x.js"], "enabled": false},},
}"#,
    );
    write(&f.home.join(".config/opencode/plugins/claude-mem.js"), "");
    let inv = read(&f.env);
    assert_eq!(inv.agents[0].error, None);
    let review = item(&inv, Kind::Skill, "review")
        .entry(AgentId::OpenCode)
        .unwrap();
    assert_eq!(review.via, "shared");
    let caveman = item(&inv, Kind::Mcp, "caveman")
        .entry(AgentId::OpenCode)
        .unwrap();
    assert_eq!(caveman.enabled, Some(false));
    assert!(inv.items.iter().any(|i| i.name == "claude-mem"));
    assert!(inv.items.iter().any(|i| i.name == "@acme/opencode-tools"));
}

#[test]
fn gemini_cli_prefers_the_shared_folder_and_honours_its_home_variable() {
    let mut f = fixture(&["gemini"]);
    let alt = f.home.join("alt");
    f.env.gemini_cli_home = Some(alt.clone().into_os_string());
    skill(&f.home.join(".agents/skills/plan"), "shared");
    skill(&alt.join(".gemini/skills/plan"), "own");
    write(
        &alt.join(".gemini/settings.json"),
        r#"{"mcpServers": {"docs": {"url": "https://docs.example/sse"}}}"#,
    );
    let inv = read(&f.env);
    let plan = item(&inv, Kind::Skill, "plan");
    assert_eq!(
        plan.entry(AgentId::GeminiCli).unwrap().source,
        "~/.agents/skills/plan"
    );
    assert_eq!(plan.shadowed.len(), 1);
    let docs = item(&inv, Kind::Mcp, "docs")
        .entry(AgentId::GeminiCli)
        .unwrap();
    assert_eq!(docs.mcp.as_ref().unwrap().transport, "sse");
}

#[test]
fn a_desktop_app_counts_as_installed() {
    let mut f = fixture(&[]);
    let apps = f.home.join("Applications");
    std::fs::create_dir_all(apps.join("Cursor.app")).unwrap();
    f.env.os = crate::paths::HostOs::MacOs;
    f.env.app_dirs = vec![apps];
    let inv = read(&f.env);
    assert_eq!(inv.installed(), vec![AgentId::Cursor]);
}

#[test]
fn an_identical_later_copy_is_not_shadowed() {
    let f = fixture(&["codex"]);
    skill(&f.home.join(".codex/skills/same"), "body");
    skill(&f.home.join(".agents/skills/same"), "body");
    let inv = read(&f.env);
    assert!(item(&inv, Kind::Skill, "same").shadowed.is_empty());
}

#[test]
fn plugins_are_never_gaps_and_unknown_hashes_never_differ() {
    let inv = read(&machine().env);
    let installed = inv.installed();
    assert!(!item(&inv, Kind::Plugin, "swarm").has_gap(&installed));
    let mut github = item(&inv, Kind::Mcp, "github").clone();
    github.agents[1].hash = None;
    assert!(!github.differs(&github.agents[1]));
}
