//! Global skill operations. Only inventory names and validated repository coordinates reach npx.
use super::CommandError;
use crate::cli::SkillVerb;
use haryx_core::{
    agents::{self, AgentEnv, AgentId, Item, Kind, spec},
    profile::{ProfileEnv, walk},
    spawn,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn error(e: impl ToString) -> CommandError {
    CommandError {
        message: e.to_string(),
        exit_code: 1,
    }
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn source_ok(s: &str) -> bool {
    if let Some(url) = s.strip_prefix("https://") {
        let Some((host, path)) = url.split_once('/') else {
            return false;
        };
        let host = match host.split_once(':') {
            Some((h, p)) if p.parse::<u16>().is_ok() && p.bytes().all(|c| c.is_ascii_digit()) => h,
            _ => host,
        };
        return host
            .split('.')
            .all(|part| identifier(part) && !part.contains('_'))
            && path
                .trim_end_matches('/')
                .split('/')
                .all(|part| part.split('@').all(identifier));
    }
    s.split_once('/').is_some_and(|(owner, repo)| {
        identifier(owner)
            && match repo.split_once('@') {
                Some((r, n)) => identifier(r) && identifier(n),
                None => identifier(repo),
            }
    })
}
/// A link is only a suggestion for the editable field. Never use it as an origin.
pub(super) fn hint(env: &AgentEnv, item: &Item) -> Option<String> {
    if item.kind != Kind::Skill || item.origin.is_some() {
        return None;
    }
    let entry = item
        .agents
        .iter()
        .find(|e| matches!(e.via.as_str(), "own" | "shared"))?;
    let dir = entry
        .source
        .strip_prefix("~/")
        .map(|rel| env.home.join(rel))
        .unwrap_or_else(|| PathBuf::from(&entry.source));
    for file in ["SKILL.md", "README.md", "README"] {
        let path = dir.join(file);
        if !path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 1024 * 1024)
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        for tail in text.split("https://github.com/").skip(1) {
            let Some((owner, rest)) = tail.split_once('/') else {
                continue;
            };
            let repo = rest
                .split(|c: char| !c.is_ascii_alphanumeric() && !"._-".contains(c))
                .next()?
                .trim_end_matches('.')
                .trim_end_matches(".git");
            if identifier(owner) && identifier(repo) {
                return Some(format!("{owner}/{repo}"));
            }
        }
    }
    None
}

pub(super) fn line(item: &Item) -> Option<String> {
    let source = item.origin.as_ref()?;
    (source_ok(source) && identifier(&item.name))
        .then(|| format!("npx skills add {source} --skill {} -g -y", item.name))
}

fn agent(id: AgentId) -> &'static str {
    if id == AgentId::Copilot {
        "github-copilot"
    } else {
        id.as_str()
    }
}
fn add(source: &str, names: &[String], to: &[AgentId]) -> Vec<String> {
    let mut args = vec!["add".into(), source.into(), "-g".into(), "-y".into()];
    if !names.is_empty() {
        args.push("--skill".into());
        args.extend_from_slice(names);
    }
    args.push("--agent".into());
    args.extend(to.iter().map(|a| agent(*a).into()));
    args
}
fn invoke(
    npx: &Path,
    args: &[String],
    home: Option<&Path>,
    json: bool,
) -> Result<(), CommandError> {
    let mut cmd = Command::new(npx);
    // Avoid resolving a project-local executable in the caller's working directory.
    let work = tempfile::tempdir().map_err(error)?;
    cmd.current_dir(work.path());
    cmd.arg("skills").args(args).env("npm_config_yes", "true");
    if let Some(dir) = home {
        cmd.env("HOME", dir)
            .env("USERPROFILE", dir)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("CODEX_HOME")
            .current_dir(dir);
    }
    let status = if json {
        let out = cmd.output().map_err(error)?;
        eprint!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        out.status
    } else {
        cmd.status().map_err(error)?
    };
    if !status.success() {
        let code = status.code().unwrap_or(1);
        return Err(CommandError {
            message: format!("npx skills exited with code {code}"),
            exit_code: u8::try_from(code).unwrap_or(1),
        });
    }
    Ok(())
}

fn copies(env: &AgentEnv, name: &str) -> Result<Vec<PathBuf>, CommandError> {
    let mut paths = vec![];
    for root in AgentId::ALL
        .into_iter()
        .flat_map(|id| spec::skill_roots(id, env))
    {
        let path = root.dir.join(name);
        if path.try_exists().map_err(error)? {
            let real = path.canonicalize().map_err(error)?;
            if !paths.contains(&real) {
                paths.push(real)
            }
        }
    }
    Ok(paths)
}

fn backup(env: &ProfileEnv, name: &str, paths: &[PathBuf]) -> Result<PathBuf, CommandError> {
    let parent = env.backups_dir();
    fs::create_dir_all(&parent).map_err(error)?;
    let dir = tempfile::Builder::new()
        .prefix(&format!(
            "skill-{name}-{}-",
            jiff::Timestamp::now().as_second()
        ))
        .tempdir_in(parent)
        .map_err(error)?
        .keep();
    eprintln!("Backup: {}", dir.display());
    for (i, path) in paths.iter().enumerate() {
        walk::copy_tree(path, &dir.join(i.to_string()).join(name)).map_err(error)?;
    }
    fs::write(
        dir.join("paths.json"),
        serde_json::to_vec_pretty(paths).map_err(error)?,
    )
    .map_err(error)?;
    Ok(dir)
}

pub fn run(profile: &ProfileEnv, action: &SkillVerb) -> Result<(), CommandError> {
    let env = AgentEnv::from_process().map_err(error)?;
    let _lock = haryx_core::locking::FileLock::lock(
        profile.store.join("skills.lock"),
        std::time::Duration::from_secs(2),
    )
    .map_err(error)?;
    let inv = agents::read(&env);
    let find = |name: &str| {
        inv.items
            .iter()
            .find(|i| i.kind == Kind::Skill && i.name == name)
    };
    let npx = || {
        spawn::resolve("npx".as_ref(), env.path_var.as_deref()).ok_or_else(|| {
            error("Skills need Node.js 20 or newer, and npx was not found. Install Node.js from https://nodejs.org, then open a new terminal and try again.")
        })
    };
    let check = |source: &str| {
        if source_ok(source) {
            Ok(())
        } else {
            Err(error(
                "Use owner/repo, owner/repo@skill or an HTTPS repository URL.",
            ))
        }
    };
    let stage = |source: &str, names: &[String], json: bool| {
        let temp = tempfile::tempdir().map_err(error)?;
        invoke(
            &npx()?,
            &add(source, names, &[AgentId::ClaudeCode]),
            Some(temp.path()),
            json,
        )?;
        Ok::<_, CommandError>(temp)
    };
    let name = match action {
        SkillVerb::Install { source, skill, to } => {
            check(source)?;
            if !skill.iter().all(|n| identifier(n)) {
                return Err(error("Invalid skill name"));
            }
            let targets = if to.is_empty() {
                inv.installed()
            } else {
                to.clone()
            };
            if targets.is_empty() {
                return Err(error("No installed agents found"));
            }
            // Discover actual folder names, including names normalized by skills, without parsing its output.
            let temp = stage(source, skill, false)?;
            let mut names = vec![];
            for entry in fs::read_dir(temp.path().join(".claude/skills")).map_err(error)? {
                let entry = entry.map_err(error)?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if !entry.path().join("SKILL.md").is_file() {
                    continue;
                }
                if !identifier(&name) {
                    return Err(error("Invalid skill name"));
                }
                if find(&name).is_some() || !copies(&env, &name)?.is_empty() {
                    let hint = if find(&name).is_some_and(|i| i.origin.is_some()) {
                        "Update"
                    } else {
                        "Set source…"
                    };
                    return Err(error(format!("{name} already exists. Use {hint} instead.")));
                }
                names.push(name);
            }
            if names.is_empty() {
                return Err(error("No matching skills in this repository"));
            }
            return invoke(&npx()?, &add(source, &names, &targets), None, false);
        }
        SkillVerb::Update { name }
        | SkillVerb::Remove { name, .. }
        | SkillVerb::Adopt { name, .. } => name,
    };
    if !identifier(name) {
        return Err(error("Invalid skill name"));
    }
    let item = find(name).ok_or_else(|| error("Skill not found"))?;
    if item
        .agents
        .iter()
        .any(|a| !matches!(a.via.as_str(), "own" | "shared"))
    {
        return Err(error("This skill is built in or managed by a plugin"));
    }
    let targets = item.agents.iter().map(|a| a.agent).collect::<Vec<_>>();
    let names = std::slice::from_ref(name);
    let paths = copies(&env, name)?;
    if paths.is_empty() {
        return Err(error("No skill folder found"));
    }
    let (source, json) = if let SkillVerb::Adopt {
        source, yes, json, ..
    } = action
    {
        check(source)?;
        if item.origin.is_some() {
            return Err(error("Already has a source. Use Update."));
        }
        let temp = stage(source, names, *json).map_err(|mut e| {
            e.message = format!(
                "{} Check that the repository contains a skill named {name}.",
                e.message
            );
            e
        })?;
        let fetched = temp.path().join(".claude/skills").join(name);
        if !fetched.join("SKILL.md").is_file() {
            return Err(error(format!("The repository has no skill named {name}")));
        }
        let hash = agents::folder_hash(&fetched).map_err(error)?.0;
        let same = paths
            .iter()
            .all(|p| agents::folder_hash(p).is_ok_and(|(h, _)| h == hash));
        if !yes {
            if *json {
                println!("{}", serde_json::json!({"same":same,"backup":null}))
            } else if same {
                println!("The repo's copy matches yours.")
            } else {
                println!(
                    "The repo's copy differs from yours. Adopting replaces your changes after a backup in {}.",
                    profile.backups_dir().display()
                )
            }
            return Ok(());
        }
        (source, *json)
    } else {
        let source = item
            .origin
            .as_ref()
            .ok_or_else(|| error("No recorded source. Use Set source… first."))?;
        check(source)?;
        if let SkillVerb::Remove { yes, .. } = action {
            if !yes {
                return Err(error("Remove requires --yes"));
            }
            return invoke(
                &npx()?,
                &["remove".into(), name.clone(), "-g".into(), "-y".into()],
                None,
                false,
            );
        }
        (source, false)
    };
    let program = npx()?;
    let dir = backup(profile, name, &paths)?;
    invoke(&program, &add(source, names, &targets), None, json)?;
    if json {
        println!("{}", serde_json::json!({"backup":dir}))
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates() {
        for bad in [
            "-x",
            "a/b;rm",
            "a/b&&x",
            "a/b c",
            "../b",
            "https:///b",
            "https://host",
            "a/b@-x",
            "a/b%PATH%",
        ] {
            assert!(!source_ok(bad), "{bad}")
        }
        for good in ["a/b", "a/b@c", "https://github.com/a/b.git"] {
            assert!(source_ok(good))
        }
        assert_eq!(
            add(
                "a/b",
                &["demo".into()],
                &[AgentId::Copilot, AgentId::GeminiCli]
            ),
            [
                "add",
                "a/b",
                "-g",
                "-y",
                "--skill",
                "demo",
                "--agent",
                "github-copilot",
                "gemini-cli"
            ]
        );
    }
}
