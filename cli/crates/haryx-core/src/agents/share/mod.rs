//! Give an agent a skill or MCP server another agent has: plan what would be written, then write it
//! with one backup per run (`haryx ai profile rollback` undoes it). Plan: `docs/agent-share-plan.md`;
//! contract: `packages/contracts/haryx/agent-share-plan.json`.
//!
//! A skill is linked to its one real folder (a junction on Windows), or copied where no link can be
//! made. An MCP server is translated into the target agent's own format and merged into its file;
//! secret values are copied as they are (the owner's choice), and the plan says so per server.

mod mcp_out;
mod skill;

use std::path::PathBuf;

use super::{AgentEnv, AgentId, Entry, Inventory, Item, Kind, Status};
use crate::error::{Error, Result};
use crate::profile::ProfileEnv;
use crate::profile::apply::Backup;

pub(crate) use mcp_out::write_server;
pub use mcp_out::{Server, can_write, servers_of};

/// What the user asked to share.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShareRequest {
    pub to: Option<AgentId>,
    /// Take every copy from this agent; by default, the copy the row's reference hash comes from.
    pub from: Option<AgentId>,
    pub kind: Option<Kind>,
    /// Only these items; empty means everything the target lacks.
    pub names: Vec<String>,
    /// Also replace different copies the target holds.
    pub replace: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Link,
    Copy,
    Add,
    Replace,
    Skip,
}

impl Verb {
    pub fn as_str(self) -> &'static str {
        match self {
            Verb::Link => "link",
            Verb::Copy => "copy",
            Verb::Add => "add",
            Verb::Replace => "replace",
            Verb::Skip => "skip",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    FromPlugin,
    Builtin,
    UnsupportedTransport,
    FileHasComments,
    Exists,
    SourceBroken,
    NotFound,
    /// The target file exists but is not valid JSON or TOML.
    TargetUnreadable,
}

impl SkipReason {
    pub fn as_str(self) -> &'static str {
        match self {
            SkipReason::FromPlugin => "from-plugin",
            SkipReason::Builtin => "builtin",
            SkipReason::UnsupportedTransport => "unsupported-transport",
            SkipReason::FileHasComments => "file-has-comments",
            SkipReason::Exists => "exists",
            SkipReason::SourceBroken => "source-broken",
            SkipReason::NotFound => "not-found",
            SkipReason::TargetUnreadable => "target-unreadable",
        }
    }
}

/// One thing to write, or not.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub kind: Kind,
    pub name: String,
    pub from: Option<AgentId>,
    pub verb: Verb,
    /// Where it goes, `~`-relative.
    pub target: String,
    /// A secret value is written there.
    pub secret: bool,
    pub notes: Vec<String>,
    pub skip: Option<SkipReason>,
    /// For a file HaryX will not rewrite: the block to paste, secret values as `${NAME}`.
    pub snippet: Option<String>,
    payload: Payload,
}

#[derive(Clone, Debug, PartialEq)]
enum Payload {
    None,
    /// The skill's real folder, and the folder to put the link at.
    Skill {
        real: PathBuf,
        at: PathBuf,
    },
    /// The server, the agent file it goes into, and that agent.
    Mcp {
        server: Box<Server>,
        file: PathBuf,
        to: AgentId,
    },
}

/// What an apply did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub backup_id: String,
    /// Names written, in order.
    pub done: Vec<String>,
    /// The action that stopped the run, and why. Earlier ones stay; rollback restores them.
    pub failed: Option<(String, String)>,
}

/// The actions for `req`, from what `inv` shows. Nothing is written.
pub fn plan(env: &AgentEnv, inv: &Inventory, req: &ShareRequest) -> Result<Vec<Action>> {
    let to = req
        .to
        .ok_or_else(|| Error::Validation("Say which agent to share to (--to)".into()))?;
    if !inv.agents.iter().any(|a| a.id == to) {
        return Err(Error::Validation(format!(
            "{} is not installed here",
            to.name()
        )));
    }
    let chosen = inv
        .items
        .iter()
        .filter(|i| i.kind != Kind::Plugin)
        .filter(|i| req.kind.is_none_or(|k| i.kind == k))
        .filter(|i| req.names.is_empty() || req.names.contains(&i.name));
    let mut actions: Vec<Action> = chosen
        .filter_map(|item| action_for(env, item, to, req))
        .collect();
    let unknown: Vec<Action> = req
        .names
        .iter()
        .filter(|n| !inv.items.iter().any(|i| &i.name == *n))
        .map(|n| skip(Kind::Skill, n, None, String::new(), SkipReason::NotFound))
        .collect();
    actions.extend(unknown);
    Ok(actions)
}

/// The action for one row, or `None` when the target already has the same copy and the row was not
/// named.
fn action_for(env: &AgentEnv, item: &Item, to: AgentId, req: &ShareRequest) -> Option<Action> {
    let named = req.names.contains(&item.name);
    let held = item.entry(to);
    let different = held.is_some_and(|e| item.differs(e) || differs_from_source(item, e, req.from));
    let replacing = held.is_some() && different && req.replace;
    if held.is_some() && !replacing {
        // The same copy, or a different one without --replace: only worth a line when asked for.
        return named.then(|| {
            let target = held.map(|e| e.source.clone()).unwrap_or_default();
            skip(item.kind, &item.name, req.from, target, SkipReason::Exists)
        });
    }
    let Some(source) = pick_source(item, to, req.from) else {
        return Some(skip(
            item.kind,
            &item.name,
            req.from,
            String::new(),
            SkipReason::NotFound,
        ));
    };
    let built = match item.kind {
        Kind::Skill => skill::plan(env, item, source, to, replacing),
        Kind::Mcp => mcp_out::plan(env, item, source, to, replacing),
        Kind::Plugin => return None,
    };
    Some(built)
}

/// With `--from`, a copy differs when it is not that agent's copy.
fn differs_from_source(item: &Item, held: &Entry, from: Option<AgentId>) -> bool {
    let Some(src) = from.and_then(|f| item.entry(f)) else {
        return false;
    };
    matches!((&held.hash, &src.hash), (Some(a), Some(b)) if a != b)
}

/// The copy to share: `from`'s, else the first copy (in agent order) whose hash is the row's
/// reference, preferring one that is not from a plugin or built in.
fn pick_source(item: &Item, to: AgentId, from: Option<AgentId>) -> Option<&Entry> {
    if let Some(f) = from {
        return item.entry(f).filter(|e| e.agent != to);
    }
    let reference = item.reference_hash();
    let candidates = || {
        item.agents
            .iter()
            .filter(move |e| e.agent != to && e.hash.as_deref() == reference)
    };
    candidates()
        .find(|e| e.via == "own" || e.via == "shared")
        .or_else(|| candidates().next())
}

fn skip(kind: Kind, name: &str, from: Option<AgentId>, target: String, why: SkipReason) -> Action {
    Action {
        kind,
        name: name.to_owned(),
        from,
        verb: Verb::Skip,
        target,
        secret: false,
        notes: Vec::new(),
        skip: Some(why),
        snippet: None,
        payload: Payload::None,
    }
}

/// The source copy cannot be shared because of how it arrives (a plugin, a built-in) or its state.
fn unsharable(entry: &Entry) -> Option<SkipReason> {
    if entry.via.starts_with("plugin:") {
        Some(SkipReason::FromPlugin)
    } else if entry.via == "builtin" {
        Some(SkipReason::Builtin)
    } else if entry.status == Status::Broken {
        Some(SkipReason::SourceBroken)
    } else {
        None
    }
}

/// `~/x` against the home folder.
fn expand(env: &AgentEnv, tilde: &str) -> PathBuf {
    match tilde.strip_prefix("~/") {
        Some(rest) => env.home.join(rest),
        None if tilde == "~" => env.home.clone(),
        None => PathBuf::from(tilde),
    }
}

/// Write every action that is not a skip, in order, after one backup labelled `share:<to>`. Stops
/// at the first failure.
pub fn apply(profile_env: &ProfileEnv, to: AgentId, actions: &[Action]) -> Result<Outcome> {
    let mut backup = Backup::new(profile_env, &format!("share:{}", to.as_str()))?;
    let mut outcome = Outcome {
        backup_id: backup.id(),
        done: Vec::new(),
        failed: None,
    };
    for action in actions.iter().filter(|a| a.skip.is_none()) {
        let result = match &action.payload {
            Payload::Skill { real, at } => skill::write(real, at, action.verb, &mut backup),
            Payload::Mcp { server, file, to } => {
                mcp_out::write(profile_env, server, &action.name, file, *to, &mut backup)
            }
            Payload::None => Ok(()),
        };
        match result {
            Ok(()) => outcome.done.push(action.name.clone()),
            Err(e) => {
                outcome.failed = Some((action.name.clone(), e.to_string()));
                break;
            }
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests;
