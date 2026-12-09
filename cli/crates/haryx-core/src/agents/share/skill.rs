//! A skill reaches another agent as a link to its one real folder: a symlink, or a junction on
//! Windows (no privilege needed). Where a link cannot be made (FAT, a network share) it is copied.

use std::path::Path;

use super::{Action, Payload, SkipReason, Verb, expand, skip, unsharable};
use crate::agents::{AgentEnv, AgentId, Entry, Item, spec};
use crate::error::{Error, Result};
use crate::fsutil;
use crate::profile::apply::Backup;
use crate::profile::walk;

pub(super) fn plan(
    env: &AgentEnv,
    item: &Item,
    source: &Entry,
    to: AgentId,
    replacing: bool,
) -> Action {
    let Some(root) = spec::skill_roots(to, env)
        .into_iter()
        .find(|r| r.via == "own")
    else {
        return skip(
            item.kind,
            &item.name,
            Some(source.agent),
            String::new(),
            SkipReason::NotFound,
        );
    };
    let at = root.dir.join(&item.name);
    let target = env.tilde(&at);
    if let Some(why) = unsharable(source) {
        return skip(item.kind, &item.name, Some(source.agent), target, why);
    }
    // Something already sits there that the agent does not read as this skill (a stray folder).
    if !replacing && at.symlink_metadata().is_ok() {
        return skip(
            item.kind,
            &item.name,
            Some(source.agent),
            target,
            SkipReason::Exists,
        );
    }
    let real = expand(env, &source.source);
    // Replacing a folder that holds (or is) the source would delete the source.
    let canonical =
        |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if replacing && at.exists() && canonical(&real).starts_with(canonical(&at)) {
        return skip(
            item.kind,
            &item.name,
            Some(source.agent),
            target,
            SkipReason::Exists,
        );
    }
    let parent = root
        .dir
        .ancestors()
        .find(|p| p.is_dir())
        .unwrap_or(&env.home);
    let linkable = fsutil::can_junction(parent, Some(&real));
    let mut notes = Vec::new();
    // The agent's skill folder is itself a link: the new skill lands where it leads, which other
    // agents may read too.
    if fsutil::is_link(&root.dir) {
        notes.push(format!(
            "{} leads to {}: the skill is put there",
            env.tilde(&root.dir),
            env.tilde(&canonical(&root.dir))
        ));
    }
    if !linkable {
        notes.push("copied: this folder cannot hold a link".to_owned());
    }
    if replacing {
        notes.push("the copy there moves into the backup".to_owned());
    }
    Action {
        kind: item.kind,
        name: item.name.clone(),
        from: Some(source.agent),
        verb: match (replacing, linkable) {
            (true, _) => Verb::Replace,
            (false, true) => Verb::Link,
            (false, false) => Verb::Copy,
        },
        target,
        secret: false,
        notes,
        skip: None,
        snippet: None,
        payload: Payload::Skill { real, at },
    }
}

/// Back up `at` (also when it does not exist, so rollback removes what is made), clear it for a
/// replace, then link, or copy when no link can be made.
pub(super) fn write(real: &Path, at: &Path, verb: Verb, backup: &mut Backup) -> Result<()> {
    if !real.is_dir() {
        return Err(Error::General(format!("{} is gone", real.display())));
    }
    backup.keep(at)?;
    if verb == Verb::Replace && at.symlink_metadata().is_ok() {
        if fsutil::is_link(at) {
            fsutil::remove_link(at)?;
        } else {
            walk::remove_any(at)?;
        }
    }
    walk::ensure_parent(at)?;
    if verb != Verb::Copy && fsutil::make_dir_link(real, at).is_ok() {
        return Ok(());
    }
    walk::copy_tree(real, at)
}
