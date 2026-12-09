//! This machine against a saved (or synced) setup profile. A profile carries only Claude Code's part
//! for now, so only that part is compared.

use std::collections::{BTreeMap, BTreeSet};

use super::{AgentId, Inventory, Kind, spec};
use crate::error::Result;
use crate::profile::catalog::Category;
use crate::profile::diff::{self, State};
use crate::profile::manifest::Manifest;
use crate::profile::plan::Ctx;
use crate::profile::store::ProfileStore;
use crate::profile::{ProfileEnv, Selection};

/// Where an item stands between this machine and the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Same,
    Differs,
    /// Here, not in the profile.
    OnlyHere,
    /// In the profile, not here.
    OnlyThere,
}

impl Standing {
    pub fn as_str(self) -> &'static str {
        match self {
            Standing::Same => "same",
            Standing::Differs => "differs",
            Standing::OnlyHere => "only-here",
            Standing::OnlyThere => "only-there",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compared {
    pub kind: Kind,
    pub name: String,
    pub agent: AgentId,
    pub standing: Standing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Against {
    pub profile: String,
    /// The agents the comparison covers.
    pub covers: Vec<AgentId>,
    pub items: Vec<Compared>,
}

/// Compare this machine with the saved profile `name`: Claude Code's skills, MCP servers and plugins,
/// and every other agent the profile carries (category `other-agents`). `inv` is this machine, for
/// the agents installed here and what they hold that the profile lacks.
pub fn against(env: &ProfileEnv, name: &str, inv: &Inventory) -> Result<Against> {
    let store = ProfileStore::new(env);
    let dir = store.require(name)?;
    let manifest = Manifest::load(&dir)?;
    let values = BTreeMap::new();
    let ctx = Ctx::new(env, &dir, &manifest, &values);
    let selection = Selection {
        categories: BTreeSet::from([
            Category::Skills,
            Category::Mcps,
            Category::Plugins,
            Category::OtherAgents,
        ]),
    };
    let installed = inv.installed();
    let readers = shared_readers(&installed);
    let mut items: Vec<Compared> = Vec::new();
    for line in diff::against_live_in(&ctx, selection)? {
        let Some((kind, name, owner)) = item_of(line.category, &line.id) else {
            continue;
        };
        let standing = match line.state {
            State::Same => Standing::Same,
            State::Differs => Standing::Differs,
            State::OnlyLeft => Standing::OnlyThere,
            State::OnlyRight => Standing::OnlyHere,
        };
        let agents = match owner {
            Owner::Agent(a) if installed.contains(&a) => vec![a],
            Owner::Agent(_) => Vec::new(),
            Owner::Shared => readers.clone(),
        };
        items.extend(agents.into_iter().map(|agent| Compared {
            kind,
            name: name.clone(),
            agent,
            standing,
        }));
    }
    let mut covers: Vec<AgentId> = vec![AgentId::ClaudeCode];
    for agent in carried(&manifest, &readers) {
        if installed.contains(&agent) && !covers.contains(&agent) {
            covers.push(agent);
        }
    }
    items.extend(only_here(inv, &covers, &items));
    Ok(Against {
        profile: name.to_owned(),
        covers,
        items,
    })
}

/// Whose copy a profile item is.
enum Owner {
    Agent(AgentId),
    /// `~/.agents/skills`: every agent that reads it.
    Shared,
}

/// Installed agents other than Claude Code that read `~/.agents/skills`.
fn shared_readers(installed: &[AgentId]) -> Vec<AgentId> {
    let probe = super::AgentEnv::with_path_env(&crate::paths::PathEnv::with_home("/h"));
    let shared = probe.agents_skills();
    installed
        .iter()
        .copied()
        .filter(|a| *a != AgentId::ClaudeCode)
        .filter(|a| {
            spec::skill_roots(*a, &probe)
                .iter()
                .any(|r| r.dir == shared)
        })
        .collect()
}

/// The agents a profile carries parts of.
fn carried(manifest: &Manifest, readers: &[AgentId]) -> Vec<AgentId> {
    let named = manifest
        .agent_skills
        .iter()
        .map(|s| s.agent.as_str())
        .chain(manifest.agent_mcps.iter().map(|m| m.agent.as_str()));
    let mut out = Vec::new();
    for name in named {
        let agents = if name == crate::profile::other_agents::SHARED {
            readers.to_vec()
        } else {
            AgentId::parse(name).into_iter().collect()
        };
        for a in agents {
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}

/// What a covered agent other than Claude Code holds here (its own or shared copy) that the profile
/// does not: the profile diff lists only the profile's items for those agents.
fn only_here(inv: &Inventory, covers: &[AgentId], known: &[Compared]) -> Vec<Compared> {
    let mut out = Vec::new();
    for item in inv.items.iter().filter(|i| i.kind != Kind::Plugin) {
        for entry in &item.agents {
            let covered = entry.agent != AgentId::ClaudeCode && covers.contains(&entry.agent);
            let portable = entry.via == "own" || entry.via == "shared";
            let listed = known
                .iter()
                .any(|c| c.agent == entry.agent && c.kind == item.kind && c.name == item.name);
            if covered && portable && !listed {
                out.push(Compared {
                    kind: item.kind,
                    name: item.name.clone(),
                    agent: entry.agent,
                    standing: Standing::OnlyHere,
                });
            }
        }
    }
    out
}

/// A profile item id as an inventory (kind, name) and whose it is: `skills/x` → skill `x` of Claude
/// Code, `mcp:x` → MCP `x`, `plugin:x@market` → plugin `x`, `agent:codex:skill:x` → Codex's skill
/// `x`, `agent:shared:skill:x` → the shared skill `x`. Files inside a skill folder are not items.
fn item_of(category: Category, id: &str) -> Option<(Kind, String, Owner)> {
    let claude =
        |kind, name: &str| Some((kind, name.to_owned(), Owner::Agent(AgentId::ClaudeCode)));
    match category {
        Category::Skills => id
            .strip_prefix("skills/")
            .filter(|n| !n.contains('/'))
            .and_then(|n| claude(Kind::Skill, n)),
        Category::Mcps => id.strip_prefix("mcp:").and_then(|n| claude(Kind::Mcp, n)),
        Category::Plugins => id.strip_prefix("plugin:").and_then(|n| {
            claude(
                Kind::Plugin,
                n.rsplit_once('@').map(|(p, _)| p).unwrap_or(n),
            )
        }),
        Category::OtherAgents => {
            let mut parts = id.strip_prefix("agent:")?.splitn(3, ':');
            let (agent, kind, name) = (parts.next()?, parts.next()?, parts.next()?);
            let kind = Kind::parse(kind)?;
            let owner = if agent == crate::profile::other_agents::SHARED {
                Owner::Shared
            } else {
                Owner::Agent(AgentId::parse(agent)?)
            };
            Some((kind, name.to_owned(), owner))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_profile_ids_to_inventory_items() {
        let plain =
            |c, id: &str| item_of(c, id).map(|(k, n, o)| (k, n, matches!(o, Owner::Shared)));
        assert_eq!(
            plain(Category::Skills, "skills/review"),
            Some((Kind::Skill, "review".into(), false))
        );
        assert_eq!(plain(Category::Skills, "skills/review/SKILL.md"), None);
        assert_eq!(
            plain(Category::Mcps, "mcp:github"),
            Some((Kind::Mcp, "github".into(), false))
        );
        assert_eq!(
            plain(Category::Plugins, "plugin:claude-mem@thedotmack"),
            Some((Kind::Plugin, "claude-mem".into(), false))
        );
        assert_eq!(
            plain(Category::OtherAgents, "agent:shared:skill:archify"),
            Some((Kind::Skill, "archify".into(), true))
        );
        assert!(matches!(
            item_of(Category::OtherAgents, "agent:codex:mcp:docs"),
            Some((Kind::Mcp, _, Owner::Agent(AgentId::Codex)))
        ));
        assert_eq!(plain(Category::OtherAgents, "agent:vim:skill:x"), None);
        assert_eq!(plain(Category::Hooks, "settings.json#hooks"), None);
    }
}
