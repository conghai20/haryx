//! Sharing on fixture homes: what the plan says, what is written, and that rollback restores it.

use serde_json::{Value, json};

use super::*;
use crate::agents::mcp::Dialect;
use crate::agents::read;
use crate::agents::tests::{Fixture, fixture, item, machine, skill, write};
use crate::paths::PathEnv;
use crate::profile::apply::rollback;

fn profile_env(f: &Fixture) -> ProfileEnv {
    ProfileEnv::from_path_env(&PathEnv::with_home(&f.home)).unwrap()
}

fn request(to: AgentId) -> ShareRequest {
    ShareRequest {
        to: Some(to),
        ..Default::default()
    }
}

fn find<'a>(actions: &'a [Action], name: &str) -> &'a Action {
    actions
        .iter()
        .find(|a| a.name == name)
        .unwrap_or_else(|| panic!("no action for {name}"))
}

#[test]
fn plan_says_what_each_item_needs_and_writes_nothing() {
    let f = machine();
    let inv = read(&f.env);
    let actions = plan(&f.env, &inv, &request(AgentId::Antigravity)).unwrap();

    let archify = find(&actions, "archify");
    assert_eq!(archify.verb, Verb::Link);
    assert_eq!(archify.target, "~/.gemini/config/skills/archify");
    assert_eq!(
        find(&actions, "mem-search").skip,
        Some(SkipReason::FromPlugin)
    );
    assert_eq!(
        find(&actions, "skill-creator").skip,
        Some(SkipReason::Builtin)
    );
    assert_eq!(
        find(&actions, "local-db").skip,
        Some(SkipReason::SourceBroken)
    );
    // The fixture's mcp_config.json is "{": never overwritten.
    assert_eq!(
        find(&actions, "github").skip,
        Some(SkipReason::TargetUnreadable)
    );
    assert!(!f.home.join(".gemini/config/skills/archify").exists());
    assert!(actions.iter().all(|a| a.kind != Kind::Plugin));
}

/// Claude Code with a skill and two servers; Codex with a commented config.toml.
fn claude_and_codex() -> Fixture {
    let f = fixture(&["claude", "codex"]);
    skill(&f.home.join(".claude/skills/deploy"), "deploy");
    write(
        &f.home.join(".claude.json"),
        r#"{"numStartups": 3, "mcpServers": {
            "docs": {"type": "http", "url": "https://docs.example/mcp", "headers": {"Authorization": "Bearer sk-live-abcdefghijklmnop1234"}},
            "stream": {"type": "sse", "url": "https://s.example/sse"}}}"#,
    );
    write(
        &f.home.join(".codex/config.toml"),
        "# my settings\nmodel = \"gpt-5\"\n\n[features]\nweb = true # keep\n",
    );
    f
}

#[test]
fn sharing_to_codex_links_the_skill_edits_toml_in_place_and_rolls_back() {
    let f = claude_and_codex();
    let before = std::fs::read(f.home.join(".codex/config.toml")).unwrap();
    let inv = read(&f.env);
    let actions = plan(&f.env, &inv, &request(AgentId::Codex)).unwrap();
    assert_eq!(find(&actions, "deploy").verb, Verb::Link);
    let docs = find(&actions, "docs");
    assert_eq!((docs.verb, docs.secret), (Verb::Add, true));
    assert!(docs.notes[0].starts_with("holds a secret"));
    assert_eq!(
        find(&actions, "stream").skip,
        Some(SkipReason::UnsupportedTransport)
    );

    let penv = profile_env(&f);
    let out = apply(&penv, AgentId::Codex, &actions).unwrap();
    assert_eq!(out.failed, None);
    assert_eq!(out.done, vec!["deploy", "docs"]);

    let link = f.home.join(".codex/skills/deploy");
    assert!(link.join("SKILL.md").is_file());
    assert!(crate::fsutil::is_link(&link));
    let toml = std::fs::read_to_string(f.home.join(".codex/config.toml")).unwrap();
    assert!(toml.starts_with("# my settings\nmodel = \"gpt-5\""));
    assert!(toml.contains("web = true # keep"));
    assert!(toml.contains("[mcp_servers.docs]"));
    assert!(toml.contains("url = \"https://docs.example/mcp\""));
    assert!(toml.contains("http_headers = { Authorization ="));

    // Codex now reads both, with the same content as Claude Code.
    let after = read(&f.env);
    assert!(
        item(&after, Kind::Mcp, "docs")
            .entry(AgentId::Codex)
            .is_some()
    );
    assert!(!item(&after, Kind::Skill, "deploy").has_gap(&after.installed()));

    rollback(&penv, Some(&out.backup_id)).unwrap();
    assert_eq!(
        std::fs::read(f.home.join(".codex/config.toml")).unwrap(),
        before
    );
    assert!(link.symlink_metadata().is_err(), "the link is removed");
}

#[test]
fn a_different_copy_is_replaced_only_when_asked_and_comes_back_on_rollback() {
    let f = claude_and_codex();
    skill(&f.home.join(".codex/skills/deploy"), "codex's own deploy");
    let inv = read(&f.env);
    let named = ShareRequest {
        names: vec!["deploy".into()],
        ..request(AgentId::Codex)
    };
    let plain = plan(&f.env, &inv, &named).unwrap();
    assert_eq!(find(&plain, "deploy").skip, Some(SkipReason::Exists));

    let replace = ShareRequest {
        replace: true,
        from: Some(AgentId::ClaudeCode),
        ..named
    };
    let actions = plan(&f.env, &inv, &replace).unwrap();
    assert_eq!(find(&actions, "deploy").verb, Verb::Replace);
    let penv = profile_env(&f);
    let out = apply(&penv, AgentId::Codex, &actions).unwrap();
    let at = f.home.join(".codex/skills/deploy");
    assert_eq!(
        std::fs::read_to_string(at.join("SKILL.md")).unwrap(),
        "deploy"
    );

    rollback(&penv, Some(&out.backup_id)).unwrap();
    assert!(!crate::fsutil::is_link(&at));
    assert_eq!(
        std::fs::read_to_string(at.join("SKILL.md")).unwrap(),
        "codex's own deploy"
    );
}

#[test]
fn a_commented_json_file_is_left_alone_with_a_snippet_without_secrets() {
    let f = claude_and_codex();
    crate::agents::tests::exe(&f.home.join("bin"), "copilot");
    write(
        &f.home.join(".copilot/mcp-config.json"),
        "// mine\n{\"mcpServers\": {}}\n",
    );
    let inv = read(&f.env);
    let actions = plan(&f.env, &inv, &request(AgentId::Copilot)).unwrap();
    let docs = find(&actions, "docs");
    assert_eq!(docs.skip, Some(SkipReason::FileHasComments));
    let snippet = docs.snippet.as_deref().unwrap();
    assert!(snippet.contains("${Authorization}"));
    assert!(!snippet.contains("sk-live"));
}

#[test]
fn sharing_into_claude_json_keeps_every_other_key() {
    let f = fixture(&["claude", "gemini"]);
    write(
        &f.home.join(".claude.json"),
        r#"{"numStartups": 3, "userID": "u"}"#,
    );
    write(
        &f.home.join(".gemini/settings.json"),
        r#"{"mcpServers": {"tool": {"command": "node", "args": ["t.js"], "env": {"K": "v"}}}}"#,
    );
    let inv = read(&f.env);
    let actions = plan(&f.env, &inv, &request(AgentId::ClaudeCode)).unwrap();
    let out = apply(&profile_env(&f), AgentId::ClaudeCode, &actions).unwrap();
    assert_eq!(out.done, vec!["tool"]);
    let doc: Value =
        serde_json::from_str(&std::fs::read_to_string(f.home.join(".claude.json")).unwrap())
            .unwrap();
    assert_eq!(doc["numStartups"], 3);
    assert_eq!(doc["userID"], "u");
    assert_eq!(
        doc["mcpServers"]["tool"],
        json!({"type": "stdio", "command": "node", "args": ["t.js"], "env": {"K": "v"}})
    );
}

#[test]
fn each_agent_gets_its_own_shape() {
    let http = Server::from_value(
        &json!({"httpUrl": "https://h.dev/mcp", "headers": {"X": "1"}}),
        Dialect::GeminiCli,
    );
    assert_eq!(http.transport, "http");
    assert_eq!(
        http.to_value(AgentId::Antigravity).unwrap(),
        json!({"serverUrl": "https://h.dev/mcp", "headers": {"X": "1"}})
    );
    assert_eq!(
        http.to_value(AgentId::GeminiCli).unwrap()["httpUrl"],
        "https://h.dev/mcp"
    );
    let stdio = Server::from_value(
        &json!({"command": "npx", "args": ["-y", "s"], "disabled": true}),
        Dialect::Standard,
    );
    assert_eq!(
        stdio.to_value(AgentId::OpenCode).unwrap(),
        json!({"type": "local", "command": ["npx", "-y", "s"], "enabled": false})
    );
    assert_eq!(stdio.to_value(AgentId::Cursor).unwrap()["disabled"], true);
    let sse = Server::from_value(
        &json!({"type": "sse", "url": "https://s"}),
        Dialect::Standard,
    );
    assert_eq!(sse.to_value(AgentId::Codex), None);
    let codex = Server::from_value(
        &json!({"url": "https://x", "bearer_token_env_var": "T"}),
        Dialect::CodexToml,
    );
    assert_eq!(codex.dropped, vec!["bearer_token_env_var"]);
}

#[test]
fn a_replace_keeps_what_only_the_target_entry_has() {
    let f = claude_and_codex();
    write(
        &f.home.join(".codex/config.toml"),
        "[mcp_servers.docs]\nurl = \"https://old.example/mcp\"\nstartup_timeout_sec = 30 # mine\n\n[mcp_servers.docs.tools.search]\napproval = \"never\"\n",
    );
    let inv = read(&f.env);
    let req = ShareRequest {
        names: vec!["docs".into()],
        replace: true,
        from: Some(AgentId::ClaudeCode),
        ..request(AgentId::Codex)
    };
    let actions = plan(&f.env, &inv, &req).unwrap();
    assert_eq!(find(&actions, "docs").verb, Verb::Replace);
    apply(&profile_env(&f), AgentId::Codex, &actions).unwrap();
    let toml = std::fs::read_to_string(f.home.join(".codex/config.toml")).unwrap();
    assert!(toml.contains("https://docs.example/mcp") && !toml.contains("old.example"));
    assert!(toml.contains("startup_timeout_sec = 30 # mine"), "{toml}");
    assert!(
        toml.contains("[mcp_servers.docs.tools.search]") && toml.contains("approval = \"never\"")
    );
}
