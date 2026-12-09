//! Category `other-agents`: the skills and MCP servers of coding agents other than Claude Code, so a
//! profile carries a whole machine's setup. Plan: `docs/agent-share-plan.md`.
//!
//! Skills travel as included folders (`Target::Extra`) stored under `files/agents/<agent>/skills/`;
//! `~/.agents/skills`, which several agents read, is stored once as agent `shared`. MCP servers travel
//! per agent in HaryX's own form (`files/agents/<agent>/mcp.json`) and are written back in that
//! agent's dialect. Home paths are tokenized and secrets redacted, as for every other part.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::catalog::Category;
use super::collect::{copy_portable, tokenize_json};
use super::items::{Item, Target};
use super::manifest::{AgentMcps, AgentSkill, FILES_DIR};
use super::plan::Ctx;
use super::secrets::SecretBook;
use super::{ProfileEnv, tokens, walk};
use crate::agents::share::{self, Server};
use crate::agents::{AgentEnv, AgentId, spec};
use crate::error::Result;

/// The `agent` of skills stored once for every agent that reads `~/.agents/skills`.
pub const SHARED: &str = "shared";
const SKILL_FILE: &str = "SKILL.md";

/// The agents' locations for this profile environment. Profiles read each agent's default home
/// (`CODEX_HOME` and the like are not followed), so two machines compare like for like.
pub fn agent_env(env: &ProfileEnv) -> AgentEnv {
    AgentEnv::with_path_env(&env.path_env)
}

/// Stored folder of an agent's skill inside a profile.
pub fn skill_path(agent: &str, name: &str) -> String {
    format!("{FILES_DIR}/agents/{agent}/skills/{name}")
}

/// Stored document of an agent's MCP servers inside a profile.
pub fn mcp_path(agent: &str) -> String {
    format!("{FILES_DIR}/agents/{agent}/mcp.json")
}

/// Copy the other agents' skills and MCP servers into the profile at `dest`.
pub fn collect(
    env: &ProfileEnv,
    dest: &Path,
    home: &str,
    book: &mut SecretBook,
) -> Result<(Vec<AgentSkill>, Vec<AgentMcps>)> {
    let aenv = agent_env(env);
    let carried: Vec<PathBuf> = [env.claude_home.join("skills"), aenv.agents_skills()]
        .iter()
        .filter_map(|d| std::fs::canonicalize(d).ok())
        .collect();
    let mut skills = Vec::new();
    for (agent, dir) in skill_roots(&aenv) {
        for (name, path) in skill_dirs(&dir) {
            // A link into a folder the profile already carries adds nothing.
            let real = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            let linked = crate::fsutil::is_link(&path);
            if linked && carried.iter().any(|c| real.starts_with(c)) {
                continue;
            }
            let stored = skill_path(&agent, &name);
            copy_portable(&path, &dest.join(&stored), home, book)?;
            skills.push(AgentSkill {
                agent: agent.clone(),
                name,
                origin: tokens::tokenize_text(&path.to_string_lossy(), home).into_owned(),
                path: stored,
            });
        }
    }
    let mut mcps = Vec::new();
    for agent in others() {
        let servers = share::servers_of(agent, &aenv);
        if servers.is_empty() {
            continue;
        }
        let map: Map<String, Value> = servers
            .into_iter()
            .map(|(name, s)| (name, s.to_neutral()))
            .collect();
        let portable = book.redact_json(&tokenize_json(&Value::Object(map), home));
        let stored = mcp_path(agent.as_str());
        walk::write_file(
            &dest.join(&stored),
            serde_json::to_string_pretty(&portable)?.as_bytes(),
        )?;
        mcps.push(AgentMcps {
            agent: agent.as_str().to_owned(),
            path: stored,
        });
    }
    Ok((skills, mcps))
}

/// Every agent but Claude Code, whose setup the other categories carry.
fn others() -> impl Iterator<Item = AgentId> {
    AgentId::ALL
        .into_iter()
        .filter(|a| *a != AgentId::ClaudeCode)
}

/// `(agent, folder)`: `~/.agents/skills` once as `shared`, then each other agent's own folders.
fn skill_roots(aenv: &AgentEnv) -> Vec<(String, PathBuf)> {
    let mut roots = vec![(SHARED.to_owned(), aenv.agents_skills())];
    for agent in others() {
        for root in spec::skill_roots(agent, aenv) {
            if root.via == "own" && !roots.iter().any(|(_, d)| *d == root.dir) {
                roots.push((agent.as_str().to_owned(), root.dir));
            }
        }
    }
    roots
}

/// The skill folders (with a `SKILL.md`) in `dir`, by name, hidden ones left out.
fn skill_dirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(n, p)| !n.starts_with('.') && p.join(SKILL_FILE).is_file())
        .collect();
    out.sort();
    out
}

/// The category's items in a stored profile. A profile may come from anywhere, so each skill must
/// be restored exactly at `<that agent's own skill folder>/<name>` (or `~/.agents/skills/<name>`),
/// and each agent must be one HaryX knows; anything else is left out.
pub fn items(ctx: &Ctx<'_>) -> Result<Vec<Item>> {
    let aenv = agent_env(ctx.env);
    let mut out: Vec<Item> = ctx
        .manifest
        .agent_skills
        .iter()
        .filter(|s| s.path == skill_path(&s.agent, &s.name))
        .filter(|s| ctx.check_extra(&s.origin, &s.path).is_ok())
        .filter(|s| {
            let live = ctx.extra_live_path(&s.origin);
            allowed_roots(&s.agent, &aenv)
                .iter()
                .any(|root| live == root.join(&s.name))
        })
        .map(|s| Item {
            category: Category::OtherAgents,
            id: format!("agent:{}:skill:{}", s.agent, s.name),
            target: Target::Extra {
                origin: s.origin.clone(),
                stored: s.path.clone(),
            },
        })
        .collect();
    for doc in &ctx.manifest.agent_mcps {
        let known = AgentId::parse(&doc.agent).is_some_and(|a| a != AgentId::ClaudeCode);
        if !known || doc.path != mcp_path(&doc.agent) {
            continue; // an agent HaryX knows, at the one place a profile stores it
        }
        let Some(Value::Object(map)) = super::items::read_json(&ctx.dir.join(&doc.path))? else {
            continue;
        };
        out.extend(map.keys().map(|key| Item {
            category: Category::OtherAgents,
            id: format!("agent:{}:mcp:{key}", doc.agent),
            target: Target::AgentMcp {
                agent: doc.agent.clone(),
                key: key.clone(),
                stored: doc.path.clone(),
            },
        }));
    }
    Ok(out)
}

/// The folders a stored skill of `agent` may be restored into: `~/.agents/skills` for `shared`,
/// else that agent's own skill folders. None for Claude Code or an agent HaryX does not know.
fn allowed_roots(agent: &str, aenv: &AgentEnv) -> Vec<PathBuf> {
    if agent == SHARED {
        return vec![aenv.agents_skills()];
    }
    match AgentId::parse(agent) {
        Some(a) if a != AgentId::ClaudeCode => spec::skill_roots(a, aenv)
            .into_iter()
            .filter(|r| r.via == "own")
            .map(|r| r.dir)
            .collect(),
        _ => Vec::new(),
    }
}

/// The stored server `key`, home and secrets filled in, with the secrets no value was found for.
pub fn incoming(ctx: &Ctx<'_>, stored: &str, key: &str) -> Result<Option<(Server, Vec<String>)>> {
    let Some(doc) = super::items::read_json(&ctx.dir.join(stored))? else {
        return Ok(None);
    };
    let Some(value) = doc.get(key) else {
        return Ok(None);
    };
    let (resolved, missing) = ctx.materialize_json(value);
    Ok(Server::from_neutral(&resolved).map(|s| (s, missing)))
}

/// The stored server as the profile holds it: home paths and secrets still as placeholders.
pub fn stored_server(dir: &Path, stored: &str, key: &str) -> Result<Option<Server>> {
    Ok(super::items::read_json(&dir.join(stored))?
        .and_then(|d| d.get(key).and_then(Server::from_neutral)))
}

/// The stored server's text, for a fingerprint (`diff`) and the secrets it names.
pub fn stored_text(dir: &Path, stored: &str, key: &str) -> Result<String> {
    Ok(super::items::read_json(&dir.join(stored))?
        .and_then(|d| d.get(key).cloned())
        .map(|v| v.to_string())
        .unwrap_or_default())
}

/// Whether a stored skill folder is one a profile may carry: `files/agents/<agent>/skills/<name>`
/// with plain names.
pub fn is_skill_path(stored: &str) -> bool {
    let Some(rest) = stored.strip_prefix(&format!("{FILES_DIR}/agents/")) else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    let plain = |s: &str| !s.is_empty() && s != "." && s != ".." && !s.contains('\\');
    matches!(parts.as_slice(), [agent, "skills", name] if plain(agent) && plain(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_restores_only_into_its_agents_own_folder() {
        let aenv = AgentEnv::with_path_env(&crate::paths::PathEnv::with_home("/h"));
        let codex = allowed_roots("codex", &aenv);
        assert!(codex.contains(&PathBuf::from("/h/.codex/skills")));
        assert!(!codex.iter().any(|r| r == &PathBuf::from("/h/.codex")));
        assert_eq!(
            allowed_roots(SHARED, &aenv),
            vec![PathBuf::from("/h/.agents/skills")]
        );
        assert!(allowed_roots("claude-code", &aenv).is_empty());
        assert!(allowed_roots("../../x", &aenv).is_empty());
    }

    /// A token in a URL query or a command argument never reaches the stored profile.
    #[test]
    fn stored_servers_carry_no_secret_values() {
        let token = "sk-live-abcdefghijklmnopqrstuvwxyz012345";
        let server = Server::from_neutral(&serde_json::json!({
            "transport": "http",
            "url": format!("https://x.example/mcp?api_key={token}"),
            "headers": {"Authorization": format!("Bearer {token}")}
        }))
        .unwrap();
        let stdio = Server::from_neutral(&serde_json::json!({
            "transport": "stdio", "command": "srv", "args": [format!("--token={token}")]
        }))
        .unwrap();
        let mut book = SecretBook::default();
        for s in [server, stdio] {
            let stored = book.redact_json(&tokenize_json(&s.to_neutral(), "/h"));
            assert!(!stored.to_string().contains(token), "{stored}");
        }
    }

    #[test]
    fn only_the_agents_skill_layout_is_accepted() {
        assert!(is_skill_path("files/agents/codex/skills/review"));
        assert!(is_skill_path("files/agents/shared/skills/archify"));
        assert!(!is_skill_path("files/agents/codex/skills/../../x"));
        assert!(!is_skill_path("files/agents/codex/mcp.json"));
        assert!(!is_skill_path("files/extra/0"));
    }
}
