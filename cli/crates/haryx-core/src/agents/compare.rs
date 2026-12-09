//! This machine against a saved (or synced) setup profile. A profile carries only Claude Code's part
//! for now, so only that part is compared.

use std::collections::{BTreeMap, BTreeSet};

use super::{AgentId, Kind};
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
    pub standing: Standing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Against {
    pub profile: String,
    /// The agents the comparison covers.
    pub covers: Vec<AgentId>,
    pub items: Vec<Compared>,
}

/// Compare the live Claude Code skills, MCP servers and plugins with the saved profile `name`.
pub fn against(env: &ProfileEnv, name: &str) -> Result<Against> {
    let store = ProfileStore::new(env);
    let dir = store.require(name)?;
    let manifest = Manifest::load(&dir)?;
    let values = BTreeMap::new();
    let ctx = Ctx::new(env, &dir, &manifest, &values);
    let selection = Selection {
        categories: BTreeSet::from([Category::Skills, Category::Mcps, Category::Plugins]),
    };
    let items = diff::against_live_in(&ctx, selection)?
        .into_iter()
        .filter_map(|line| {
            let (kind, name) = item_of(line.category, &line.id)?;
            Some(Compared {
                kind,
                name,
                standing: match line.state {
                    State::Same => Standing::Same,
                    State::Differs => Standing::Differs,
                    State::OnlyLeft => Standing::OnlyThere,
                    State::OnlyRight => Standing::OnlyHere,
                },
            })
        })
        .collect();
    Ok(Against {
        profile: name.to_owned(),
        covers: vec![AgentId::ClaudeCode],
        items,
    })
}

/// A profile item id as an inventory (kind, name): `skills/x` → skill `x`, `mcp:x` → MCP `x`,
/// `plugin:x@market` → plugin `x`. Files inside a skill folder are not items of their own.
fn item_of(category: Category, id: &str) -> Option<(Kind, String)> {
    match category {
        Category::Skills => id
            .strip_prefix("skills/")
            .filter(|n| !n.contains('/'))
            .map(|n| (Kind::Skill, n.to_owned())),
        Category::Mcps => id.strip_prefix("mcp:").map(|n| (Kind::Mcp, n.to_owned())),
        Category::Plugins => id.strip_prefix("plugin:").map(|n| {
            let name = n.rsplit_once('@').map(|(p, _)| p).unwrap_or(n);
            (Kind::Plugin, name.to_owned())
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_profile_ids_to_inventory_items() {
        assert_eq!(
            item_of(Category::Skills, "skills/review"),
            Some((Kind::Skill, "review".into()))
        );
        assert_eq!(item_of(Category::Skills, "skills/review/SKILL.md"), None);
        assert_eq!(
            item_of(Category::Mcps, "mcp:github"),
            Some((Kind::Mcp, "github".into()))
        );
        assert_eq!(
            item_of(Category::Plugins, "plugin:claude-mem@thedotmack"),
            Some((Kind::Plugin, "claude-mem".into()))
        );
        assert_eq!(item_of(Category::Hooks, "settings.json#hooks"), None);
    }
}
