//! What every coding agent on this machine can use: skills, MCP servers and plugins, read from each
//! agent's own files and never written. Plan: `docs/agent-inventory-plan.md`; contract:
//! `packages/contracts/haryx/agent-inventory.json`.
//!
//! Each agent ([`AgentId`]) lists the places it reads, in its own order of precedence ([`spec`]). The
//! first copy of a name an agent reads is the one it uses; later copies with other content are
//! `shadowed`. A copy reached through a symlink is reported at its real place.

pub mod compare;
pub mod env;
pub(crate) mod jsonc;
mod mcp;
mod plugins;
pub mod share;
mod skills;
pub mod spec;

use std::collections::BTreeMap;
use std::path::PathBuf;

pub use env::AgentEnv;
pub use spec::AgentId;

pub use crate::profile::inventory::Status;

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Skill,
    Mcp,
    Plugin,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Skill, Kind::Mcp, Kind::Plugin];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Skill => "skill",
            Kind::Mcp => "mcp",
            Kind::Plugin => "plugin",
        }
    }

    pub fn parse(text: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == text)
    }
}

/// How an MCP server is reached, with names only: never a value of an env var, header or token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpInfo {
    /// `stdio`, `http` or `sse`.
    pub transport: &'static str,
    /// The program a stdio server runs (its first word only; arguments may hold secrets).
    pub command: Option<String>,
    /// The host of a remote server.
    pub host: Option<String>,
    /// Names of the env vars and headers it is given, sorted.
    pub env_keys: Vec<String>,
}

/// A skill folder's size and its newest file: what tells two different copies apart for a person
/// choosing which one to keep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderStats {
    /// Bytes of the files hashed.
    pub bytes: u64,
    /// The newest of those files' modification times, in Unix seconds; `None` when none could be read.
    pub modified: Option<i64>,
}

/// One copy of an item, as one agent reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub agent: AgentId,
    /// Where it is, with the home folder written `~`. For a plugin of a marketplace, the marketplace.
    pub source: String,
    /// `own`, `shared`, `builtin` or `plugin:<name>`.
    pub via: String,
    pub hash: Option<String>,
    pub status: Status,
    /// On or off where the agent records it; `None` when it keeps no such switch in a file.
    pub enabled: Option<bool>,
    pub mcp: Option<McpInfo>,
    /// For a skill folder that could be read; `None` for MCP servers and plugins.
    pub stats: Option<FolderStats>,
}

/// A copy an agent does not use because an earlier one of the same name wins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shadowed {
    pub agent: AgentId,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
    /// For a skill installed with `npx skills`, the repository it came from.
    pub origin: Option<String>,
    /// One entry per agent that uses it, in [`AgentId::ALL`] order.
    pub agents: Vec<Entry>,
    pub shadowed: Vec<Shadowed>,
}

impl Item {
    pub fn entry(&self, agent: AgentId) -> Option<&Entry> {
        self.agents.iter().find(|e| e.agent == agent)
    }

    /// The hash the row's copies are compared with: the first one that is known.
    pub fn reference_hash(&self) -> Option<&str> {
        self.agents.iter().find_map(|e| e.hash.as_deref())
    }

    /// `entry` is a different copy: its hash is known and is not the reference. An unknown hash is
    /// never "different". The apps apply the same rule.
    pub fn differs(&self, entry: &Entry) -> bool {
        matches!(
            (entry.hash.as_deref(), self.reference_hash()),
            (Some(a), Some(b)) if a != b
        )
    }

    /// Some installed agent lacks it, or holds a different copy. Plugins are never gaps: they
    /// cannot move between agents. The apps apply the same rule.
    pub fn has_gap(&self, installed: &[AgentId]) -> bool {
        self.kind != Kind::Plugin
            && (installed.iter().any(|a| self.entry(*a).is_none())
                || self.agents.iter().any(|e| self.differs(e)))
    }
}

/// An installed agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentReport {
    pub id: AgentId,
    /// Its home folder, `~`-relative.
    pub home: String,
    /// Files of this agent that could not be read, joined; its other items are still listed.
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inventory {
    pub agents: Vec<AgentReport>,
    pub not_installed: Vec<AgentId>,
    pub items: Vec<Item>,
}

impl Inventory {
    pub fn installed(&self) -> Vec<AgentId> {
        self.agents.iter().map(|a| a.id).collect()
    }
}

/// One copy found by a reader, before grouping.
#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub kind: Kind,
    pub name: String,
    /// The real place, for telling a second route to the same copy from a different copy.
    pub real: PathBuf,
    pub hash: Option<String>,
    pub source: String,
    pub via: String,
    pub status: Status,
    pub enabled: Option<bool>,
    pub mcp: Option<McpInfo>,
    pub stats: Option<FolderStats>,
}

/// Read every installed agent. One agent's unreadable file fills its `error` and nothing else.
pub fn read(env: &AgentEnv) -> Inventory {
    let mut agents = Vec::new();
    let mut not_installed = Vec::new();
    let mut found: Vec<(AgentId, Found)> = Vec::new();
    let cache = skills::HashCache::default();
    for id in AgentId::ALL {
        if !env.is_installed(id) {
            not_installed.push(id);
            continue;
        }
        let (copies, errors) = spec::collect(id, env, &cache);
        found.extend(copies.into_iter().map(|f| (id, f)));
        agents.push(AgentReport {
            id,
            home: env.tilde(&spec::home(id, env)),
            error: (!errors.is_empty()).then(|| errors.join("; ")),
        });
    }
    let origins = skills::lock_origins(env);
    Inventory {
        agents,
        not_installed,
        items: group(found, &origins, env),
    }
}

/// Group copies by (kind, name); per agent the first copy wins.
fn group(
    found: Vec<(AgentId, Found)>,
    origins: &BTreeMap<String, String>,
    env: &AgentEnv,
) -> Vec<Item> {
    let mut items: BTreeMap<(Kind, String), Item> = BTreeMap::new();
    let mut seen: BTreeMap<(Kind, String, AgentId), PathBuf> = BTreeMap::new();
    let shared = format!("{}/", env.tilde(&env.agents_skills()));
    for (agent, f) in found {
        let key = (f.kind, f.name.clone());
        let item = items.entry(key).or_insert_with(|| Item {
            kind: f.kind,
            name: f.name.clone(),
            origin: None,
            agents: Vec::new(),
            shadowed: Vec::new(),
        });
        match seen.get(&(f.kind, f.name.clone(), agent)) {
            Some(real) if *real == f.real => {}
            // Another copy: listed only when its content is known to differ from the one in use.
            Some(_) => {
                let used = item.entry(agent).and_then(|e| e.hash.as_deref());
                if matches!((used, f.hash.as_deref()), (Some(a), Some(b)) if a != b) {
                    item.shadowed.push(Shadowed {
                        agent,
                        source: f.source,
                    });
                }
            }
            None => {
                seen.insert((f.kind, f.name.clone(), agent), f.real.clone());
                if f.kind == Kind::Skill && f.source.starts_with(&shared) {
                    item.origin = origins.get(&f.name).cloned();
                }
                item.agents.push(Entry {
                    agent,
                    source: f.source,
                    via: f.via,
                    hash: f.hash,
                    status: f.status,
                    enabled: f.enabled,
                    mcp: f.mcp,
                    stats: f.stats,
                });
            }
        }
    }
    items.into_values().collect()
}

#[cfg(test)]
mod tests;
