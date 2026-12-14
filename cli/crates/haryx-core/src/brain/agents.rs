//! `haryx brain agents on|off`: one `second-brain` skill under `<store>/brain/skill/`, linked into
//! every installed agent's own skill folder (a symlink, a junction on Windows, a copy where neither
//! can be made). The skill holds no machine path: it tells the agent to ask HaryX where the vault
//! is, so the same skill is right on every machine and in a setup profile.

use std::path::{Path, PathBuf};

use super::config::{BrainStore, SkippedAgent};
use super::scaffold::RULES;
use crate::agents::env::AgentEnv;
use crate::agents::spec::{self, AgentId};
use crate::error::{Error, Result};
use crate::fsutil;

pub const SKILL_NAME: &str = "second-brain";

/// `SKILL.md`.
pub fn skill_text() -> String {
    format!(
        "---\n\
         name: {SKILL_NAME}\n\
         description: The user's second brain, an Obsidian vault of notes. Use it to look up what \
         the user wrote down, or to save a note, idea, summary or research for later.\n\
         ---\n\n\
         # Second brain\n\n\
         Find the vault first: run `haryx brain status --json` and read `path`. When `configured` \
         is false there is no vault on this machine; say so and stop.\n\n\
         {RULES}"
    )
}

/// Where the one real copy lives.
pub fn skill_dir(store: &BrainStore) -> PathBuf {
    store.root().join("skill").join(SKILL_NAME)
}

/// Write (or refresh) the real skill folder.
pub fn write_skill(store: &BrainStore) -> Result<PathBuf> {
    let dir = skill_dir(store);
    std::fs::create_dir_all(&dir)
        .map_err(|e| Error::General(format!("cannot create {}: {e}", dir.display())))?;
    let file = dir.join("SKILL.md");
    std::fs::write(&file, skill_text())
        .map_err(|e| Error::General(format!("cannot write {}: {e}", file.display())))?;
    Ok(dir)
}

/// The agent's own skill folder: the first one that is not built in or shared with other agents.
fn own_root(id: AgentId, env: &AgentEnv) -> Option<PathBuf> {
    spec::skill_roots(id, env)
        .into_iter()
        .find(|r| r.via == "own")
        .map(|r| r.dir)
}

/// `at` is this skill: a link to `real`, or a copy of it.
fn is_ours(at: &Path, real: &Path) -> bool {
    if fsutil::is_link(at) {
        return fsutil::link_points_at(at, real);
    }
    std::fs::read_to_string(at.join("SKILL.md")).is_ok_and(|t| t == skill_text())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkReport {
    pub linked: Vec<String>,
    pub skipped: Vec<SkippedAgent>,
}

/// Link the skill into every installed agent.
pub fn link(env: &AgentEnv, real: &Path) -> LinkReport {
    let mut report = LinkReport::default();
    for id in AgentId::ALL.into_iter().filter(|id| env.is_installed(*id)) {
        let skip = |reason: String| SkippedAgent {
            agent: id.as_str().to_owned(),
            reason,
        };
        let Some(root) = own_root(id, env) else {
            report.skipped.push(skip("it has no skill folder".into()));
            continue;
        };
        match link_one(&root.join(SKILL_NAME), real) {
            Ok(()) => report.linked.push(id.as_str().to_owned()),
            Err(reason) => report.skipped.push(skip(reason)),
        }
    }
    report
}

fn link_one(at: &Path, real: &Path) -> std::result::Result<(), String> {
    if at.symlink_metadata().is_ok() {
        return if is_ours(at, real) {
            refresh_copy(at, real)
        } else {
            Err(format!("{} is another skill of that name", at.display()))
        };
    }
    let parent = at.parent().unwrap_or(at);
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("cannot write {}: {e}", parent.display()))?;
    if fsutil::make_dir_link(real, at).is_ok() {
        return Ok(());
    }
    std::fs::create_dir_all(at).map_err(|e| format!("cannot write {}: {e}", at.display()))?;
    refresh_copy(at, real)
}

/// A copy (not a link) gets the current `SKILL.md`.
fn refresh_copy(at: &Path, real: &Path) -> std::result::Result<(), String> {
    if fsutil::is_link(at) {
        return Ok(());
    }
    std::fs::copy(real.join("SKILL.md"), at.join("SKILL.md"))
        .map(|_| ())
        .map_err(|e| format!("cannot write {}: {e}", at.display()))
}

/// Remove the skill from every agent it reached; another skill of the same name is left alone.
/// Returns the agents it was removed from.
pub fn unlink(env: &AgentEnv, real: &Path) -> Vec<String> {
    let mut removed = Vec::new();
    for id in AgentId::ALL {
        let Some(at) = own_root(id, env).map(|r| r.join(SKILL_NAME)) else {
            continue;
        };
        if at.symlink_metadata().is_err() || !is_ours(&at, real) {
            continue;
        }
        let gone = if fsutil::is_link(&at) {
            fsutil::remove_link(&at)
        } else {
            std::fs::remove_dir_all(&at)
        };
        match gone {
            Ok(()) => removed.push(id.as_str().to_owned()),
            Err(e) => log::warn!("cannot remove {}: {e}", at.display()),
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::PathEnv;

    /// A fixture home where Claude Code and Codex are installed (fake programs on PATH).
    fn env(home: &Path) -> AgentEnv {
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["claude", "codex"] {
            let p = bin.join(if cfg!(windows) {
                format!("{name}.exe")
            } else {
                name.into()
            });
            std::fs::write(&p, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let mut env = AgentEnv::with_path_env(&PathEnv::with_home(home));
        env.path_var = Some(bin.into_os_string());
        env
    }

    #[test]
    fn the_skill_names_no_machine_path() {
        let text = skill_text();
        assert!(text.starts_with("---\nname: second-brain\n"));
        assert!(text.contains("haryx brain status --json"));
        assert!(text.contains("inbox/"));
        assert!(!text.contains("/Users/") && !text.contains("Documents"));
    }

    #[test]
    fn links_into_installed_agents_and_removes_only_its_own() {
        let home = tempfile::tempdir().unwrap();
        let env = env(home.path());
        let store = BrainStore::at(&home.path().join("store"));
        let real = write_skill(&store).unwrap();
        let report = link(&env, &real);
        assert_eq!(report.linked, vec!["claude-code", "codex"]);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let claude = env.claude_home.join("skills").join(SKILL_NAME);
        assert_eq!(
            std::fs::read_to_string(claude.join("SKILL.md")).unwrap(),
            skill_text()
        );
        assert_eq!(link(&env, &real), report, "a second run changes nothing");

        // The user's own skill of that name in Codex is left alone.
        let codex = home.path().join(".codex/skills").join(SKILL_NAME);
        fsutil::remove_link(&codex).unwrap();
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(codex.join("SKILL.md"), "mine").unwrap();
        let report = link(&env, &real);
        assert_eq!(report.linked, vec!["claude-code"]);
        assert_eq!(report.skipped[0].agent, "codex");

        assert_eq!(unlink(&env, &real), vec!["claude-code"]);
        assert!(claude.symlink_metadata().is_err());
        assert_eq!(
            std::fs::read_to_string(codex.join("SKILL.md")).unwrap(),
            "mine"
        );
    }
}
