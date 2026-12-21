//! Workflows: `_workflows/<name>/SKILL.md` in the vault, steps the user's AI agents follow. A
//! workflow reaches the agents of a machine only once the user applies it there: the approved text
//! is copied to `<store>/brain/workflows/<name>/` and that copy is linked as a skill, so a later
//! change in the vault (another machine, GitHub, an agent) waits for the user to apply it again.
//! Plan: `docs/second-brain-workflows-plan.md`; contract: `packages/contracts/haryx/brain-workflows.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::agents::{self, LinkReport};
use super::config::{BrainState, BrainStore, SkippedAgent, WorkflowRun, WorkflowSchedule};
use crate::agents::env::AgentEnv;
use crate::fsutil::{self, WriteOptions};

pub mod generate;
pub mod presets;
pub mod run;
pub mod schedule;
#[cfg(test)]
mod tests;

/// The vault folder that holds the workflows.
pub const DIR: &str = "_workflows";
pub const FILE: &str = "SKILL.md";
/// Larger is not a workflow: every agent session loads it.
const MAX_BYTES: u64 = 64 * 1024;
const MAX_NAME: usize = 64;
/// Names a workflow cannot take: HaryX's own skill.
const RESERVED: &[&str] = &[super::agents::SKILL_NAME];

/// `con`, `nul`, `com1` and the like: Windows cannot make a folder of that name.
fn is_windows_device(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|p| {
            name.strip_prefix(p)
                .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
        })
}

/// Files the OS drops into folders; they never make a workflow invalid.
const OS_FILES: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkflowState {
    /// In the vault, never applied on this machine.
    NotApplied,
    /// The applied copy is the vault's text.
    Applied,
    /// The vault's text differs from the applied copy, which the agents keep following.
    Changed,
    /// Not a workflow HaryX can apply: see `problem`.
    Invalid,
}

/// One workflow, as `workflows[]` in the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workflow {
    pub name: String,
    pub description: Option<String>,
    pub state: WorkflowState,
    /// The vault file's hash as listed; `apply --sha` takes it back.
    pub sha256: Option<String>,
    pub agents_linked: Vec<String>,
    pub agents_skipped: Vec<SkippedAgent>,
    pub problem: Option<String>,
    /// Set on this machine only; runs the applied copy.
    pub schedule: Option<WorkflowSchedule>,
    /// When the schedule runs it next (UTC); in the past while it waits for the background sync.
    pub next_run: Option<String>,
    pub last_run: Option<WorkflowRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetEntry {
    pub name: String,
    pub title: String,
    pub description: String,
    /// Its folder is already in the vault.
    pub added: bool,
}

/// `haryx brain workflow list --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowList {
    pub dir: String,
    pub workflows: Vec<Workflow>,
    pub presets: Vec<PresetEntry>,
    pub providers: Vec<generate::ProviderEntry>,
}

#[derive(Debug, thiserror::Error)]
pub enum WorkflowError {
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    /// The vault's text is not the one the user was shown.
    #[error("{0}")]
    Changed(String),
    #[error("{0}")]
    Exists(String),
    #[error("{0}")]
    Io(String),
    /// The provider cannot draft here (not verified, not installed, a flag gone).
    #[error("{0}")]
    Unsupported(String),
    /// The provider ran but gave no draft.
    #[error("{0}")]
    Failed(String),
}

pub type Result<T> = std::result::Result<T, WorkflowError>;

pub(crate) fn io(path: &Path, e: std::io::Error) -> WorkflowError {
    WorkflowError::Io(format!("{}: {e}", path.display()))
}

/// A workflow's name: its folder's name and its skill's name. Checked before any path is built
/// from it, so it can never leave the folder it names.
pub fn check_name(name: &str) -> std::result::Result<(), String> {
    if RESERVED.contains(&name) || is_windows_device(name) {
        return Err(format!("'{name}' is reserved; choose another name."));
    }
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "A workflow's name may only hold lowercase letters, digits and dashes (at most \
             {MAX_NAME}), and must not start with a dash: '{name}' does not."
        ))
    }
}

/// `<vault>/_workflows/<name>`. `name` must have passed [`check_name`].
fn folder(vault: &Path, name: &str) -> PathBuf {
    vault.join(DIR).join(name)
}

/// Where this machine keeps the applied copy that the agents link to.
pub fn applied_dir(store: &BrainStore, name: &str) -> PathBuf {
    store.root().join("workflows").join(name)
}

pub fn sha256_hex(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// A workflow that can be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Valid {
    pub text: String,
    pub description: String,
    pub sha256: String,
}

/// The `name` and `description` of a `SKILL.md`'s frontmatter (`---` lines), when it has one.
fn frontmatter(text: &str) -> Option<(Option<String>, Option<String>)> {
    let rest = text
        .strip_prefix("---\n")
        .or(text.strip_prefix("---\r\n"))?;
    let end = rest.lines().position(|l| l.trim_end() == "---")?;
    let lines: Vec<&str> = rest.lines().take(end).collect();
    // A repeated key could read one way here and another way to an agent's YAML parser.
    for key in ["name:", "description:"] {
        if lines.iter().filter(|l| l.starts_with(key)).count() > 1 {
            return None;
        }
    }
    let value = |key: &str| {
        let at = lines
            .iter()
            .position(|l| l.strip_prefix(key).is_some_and(|r| r.starts_with(':')))?;
        let first = lines[at][key.len() + 1..].trim();
        // A folded or literal block (`>`, `|`): the indented lines after it.
        let text = if first.is_empty() || first.starts_with(['>', '|']) {
            lines[at + 1..]
                .iter()
                .take_while(|l| l.starts_with([' ', '\t']))
                .map(|l| l.trim())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            first.trim_matches(['"', '\'']).to_owned()
        };
        Some(text).filter(|t| !t.is_empty())
    };
    Some((value("name"), value("description")))
}

/// A control character other than tab and line breaks, or a Unicode format character (zero-width,
/// bidi overrides, tag characters): each can hide text from the person reviewing it.
fn is_hidden(c: char) -> bool {
    if c.is_control() {
        return !matches!(c, '\n' | '\r' | '\t');
    }
    matches!(
        u32::from(c),
        0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x180E | 0x200B..=0x200F
            | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB
            | 0x110BD | 0xE0001 | 0xE0020..=0xE007F
    )
}

/// Check a workflow's text: frontmatter whose `name` is `name` and with a `description`.
pub fn check_text(name: &str, text: &str) -> std::result::Result<Valid, String> {
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("{FILE} is larger than {} KB.", MAX_BYTES / 1024));
    }
    // What the user reviews must be what the agents read: nothing hidden or redrawn.
    if let Some(c) = text.chars().find(|c| is_hidden(*c)) {
        return Err(format!(
            "{FILE} holds an invisible or control character (U+{:04X}); remove it.",
            u32::from(c)
        ));
    }
    let Some((found, description)) = frontmatter(text) else {
        return Err(format!(
            "{FILE} must start with a properties block (--- lines) holding name and description, \
             each once."
        ));
    };
    if found.as_deref() != Some(name) {
        return Err(format!(
            "The name in {FILE} must be '{name}', the folder's name."
        ));
    }
    let Some(description) = description else {
        return Err(format!(
            "{FILE} needs a description: it tells the agents when to use the workflow."
        ));
    };
    Ok(Valid {
        text: text.to_owned(),
        description,
        sha256: sha256_hex(text),
    })
}

/// Read and check `_workflows/<name>`: a real folder (not a link) holding only a real `SKILL.md`.
pub fn read(vault: &Path, name: &str) -> std::result::Result<Valid, String> {
    check_name(name)?;
    let dir = folder(vault, name);
    let is_real_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
    if !is_real_dir(&vault.join(DIR)) || !is_real_dir(&dir) {
        return Err(format!("{DIR}/{name} is not a folder."));
    }
    let entries = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if file != FILE && !OS_FILES.contains(&file.as_str()) {
            return Err(format!(
                "Only {FILE} may be in a workflow's folder; remove '{file}'."
            ));
        }
    }
    let path = dir.join(FILE);
    let meta = std::fs::symlink_metadata(&path).map_err(|_| format!("{FILE} is missing."))?;
    if !meta.is_file() {
        return Err(format!("{FILE} must be a plain file, not a link."));
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("{FILE} is larger than {} KB.", MAX_BYTES / 1024));
    }
    let text = std::fs::read_to_string(&path).map_err(|_| format!("{FILE} is not UTF-8 text."))?;
    check_text(name, &text)
}

/// The workflow folders in the vault, sorted; dot folders and files are not workflows.
pub fn names(vault: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(vault.join(DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// Every workflow in the vault, with its state on this machine.
pub fn list(vault: &Path, state: &BrainState) -> Vec<Workflow> {
    let tz = jiff::tz::TimeZone::system();
    names(vault)
        .into_iter()
        .map(|name| {
            let applied = state.workflows.get(&name);
            let (linked, skipped) = applied
                .map(|a| (a.agents_linked.clone(), a.agents_skipped.clone()))
                .unwrap_or_default();
            let (state, description, sha256, problem) = match read(vault, &name) {
                Err(problem) => (WorkflowState::Invalid, None, None, Some(problem)),
                Ok(v) => {
                    let state = match applied {
                        None => WorkflowState::NotApplied,
                        Some(a) if a.sha256 == v.sha256 => WorkflowState::Applied,
                        Some(_) => WorkflowState::Changed,
                    };
                    (state, Some(v.description), Some(v.sha256), None)
                }
            };
            let schedule = applied.and_then(|a| a.schedule.clone());
            Workflow {
                next_run: applied.and_then(|a| schedule::next_run_iso(a, &tz)),
                last_run: applied.and_then(|a| a.last_run.clone()),
                schedule,
                name,
                description,
                state,
                sha256,
                agents_linked: linked,
                agents_skipped: skipped,
                problem,
            }
        })
        .collect()
}

pub fn presets(vault: &Path) -> Vec<PresetEntry> {
    presets::PRESETS
        .iter()
        .map(|p| PresetEntry {
            name: p.name.into(),
            title: p.title.into(),
            description: p.description.into(),
            added: folder(vault, p.name).exists(),
        })
        .collect()
}

/// Write `text` as `_workflows/<name>/SKILL.md`; an existing folder only with `replace`.
pub fn write_draft(vault: &Path, name: &str, text: &str, replace: bool) -> Result<PathBuf> {
    check_name(name).map_err(WorkflowError::Invalid)?;
    let dir = folder(vault, name);
    if dir.symlink_metadata().is_ok() && !replace {
        return Err(WorkflowError::Exists(format!(
            "{DIR}/{name} is already in the vault."
        )));
    }
    // Never through a link: a synced `_workflows` pointing at an agent's skill folder would put
    // the text there unreviewed.
    for p in [vault.join(DIR), dir.clone()] {
        match p.symlink_metadata() {
            Ok(m) if !m.is_dir() => {
                return Err(WorkflowError::Invalid(format!(
                    "{} is a link or a file, not a folder; HaryX does not write through it.",
                    p.display()
                )));
            }
            Ok(_) => {}
            Err(_) => std::fs::create_dir(&p).map_err(|e| io(&p, e))?,
        }
    }
    let file = dir.join(FILE);
    let opts = WriteOptions {
        mode: 0o644,
        follow_symlinks: false,
    };
    fsutil::atomic_write_text(&file, text, opts).map_err(|e| io(&file, e))?;
    Ok(file)
}

/// `haryx brain workflow add <preset>`: the preset's text into the vault, not applied.
pub fn add_preset(vault: &Path, name: &str) -> Result<PathBuf> {
    let preset = presets::find(name).ok_or_else(|| {
        let known: Vec<&str> = presets::PRESETS.iter().map(|p| p.name).collect();
        WorkflowError::NotFound(format!(
            "No preset '{name}'. Presets: {}.",
            known.join(", ")
        ))
    })?;
    write_draft(vault, preset.name, preset.text, false)
}

/// Apply the vault's text on this machine. With `expected`, refuse unless the vault file still has
/// that hash: what is applied is what the user was shown.
pub fn apply(
    vault: &Path,
    store: &BrainStore,
    env: &AgentEnv,
    name: &str,
    expected: Option<&str>,
) -> Result<Workflow> {
    check_name(name).map_err(WorkflowError::Invalid)?;
    if !folder(vault, name).exists() {
        return Err(WorkflowError::NotFound(format!(
            "No workflow '{name}' in {DIR}/."
        )));
    }
    let valid = read(vault, name).map_err(WorkflowError::Invalid)?;
    if expected.is_some_and(|sha| sha != valid.sha256) {
        return Err(WorkflowError::Changed(format!(
            "'{name}' changed since it was shown; review it again before applying."
        )));
    }
    let dir = applied_dir(store, name);
    std::fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
    let file = dir.join(FILE);
    let opts = WriteOptions {
        mode: 0o644,
        follow_symlinks: false,
    };
    fsutil::atomic_write_text(&file, &valid.text, opts).map_err(|e| io(&file, e))?;
    let report = agents::link_skill(env, name, &dir);
    record(store, name, &valid.sha256, &report)?;
    let applied = store
        .state()
        .workflows
        .get(name)
        .cloned()
        .unwrap_or_default();
    Ok(Workflow {
        name: name.to_owned(),
        description: Some(valid.description),
        state: WorkflowState::Applied,
        sha256: Some(valid.sha256),
        agents_linked: report.linked,
        agents_skipped: report.skipped,
        problem: None,
        next_run: schedule::next_run_iso(&applied, &jiff::tz::TimeZone::system()),
        schedule: applied.schedule,
        last_run: applied.last_run,
    })
}

fn record(store: &BrainStore, name: &str, sha256: &str, report: &LinkReport) -> Result<()> {
    store
        .update_state(|s| {
            // A new approval keeps the schedule and the last run.
            let applied = s.workflows.entry(name.to_owned()).or_default();
            applied.sha256 = sha256.to_owned();
            applied.agents_linked = report.linked.clone();
            applied.agents_skipped = report.skipped.clone();
        })
        .map(drop)
        .map_err(|e| WorkflowError::Io(e.to_string()))
}

/// Take the workflow away from this machine's agents and forget it was applied. The vault keeps
/// it. Returns the agents it was removed from.
pub fn remove(store: &BrainStore, env: &AgentEnv, name: &str) -> Result<Vec<String>> {
    check_name(name).map_err(WorkflowError::Invalid)?;
    let dir = applied_dir(store, name);
    let removed = agents::unlink_skill(env, name, &dir);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| io(&dir, e))?;
    }
    store
        .update_state(|s| {
            s.workflows.remove(name);
        })
        .map_err(|e| WorkflowError::Io(e.to_string()))?;
    Ok(removed)
}

/// [`remove`], and delete its folder from the vault (other machines remove it at their next sync).
pub fn delete(vault: &Path, store: &BrainStore, env: &AgentEnv, name: &str) -> Result<Vec<String>> {
    let removed = remove(store, env, name)?;
    let dir = folder(vault, name);
    let parent_is_real = vault.join(DIR).symlink_metadata().is_ok_and(|m| m.is_dir());
    match dir.symlink_metadata() {
        // Through a linked `_workflows` the folder would be somewhere else: leave it.
        _ if !parent_is_real => {}
        // A link: remove the entry itself, never what it points at.
        Ok(_) if fsutil::is_link(&dir) => fsutil::remove_link(&dir).map_err(|e| io(&dir, e))?,
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(&dir).map_err(|e| io(&dir, e))?,
        Ok(_) => std::fs::remove_file(&dir).map_err(|e| io(&dir, e))?,
        Err(_) => {}
    }
    Ok(removed)
}

/// Remove every applied workflow from this machine's agents (the vault is being disconnected).
pub fn remove_all(store: &BrainStore, env: &AgentEnv) {
    for name in store.state().workflows.into_keys() {
        if let Err(e) = remove(store, env, &name) {
            log::warn!("workflow {name}: {e}");
        }
    }
}

/// The applied copy against the vault's text: `git diff --no-index` output, empty when the same.
/// Not applied yet: the vault's whole text.
pub fn diff(vault: &Path, store: &BrainStore, name: &str) -> Result<String> {
    check_name(name).map_err(WorkflowError::Invalid)?;
    let current = folder(vault, name).join(FILE);
    let applied = applied_dir(store, name).join(FILE);
    // The same checks as apply: a linked or oversized file is never shown.
    let valid = read(vault, name).map_err(WorkflowError::Invalid)?;
    if !applied.is_file() {
        return Ok(valid.text);
    }
    let out = std::process::Command::new("git")
        .args(["diff", "--no-index", "--no-color", "--"])
        .arg(&applied)
        .arg(&current)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| WorkflowError::Io(format!("git: {e}")))?;
    match out.status.code() {
        Some(0 | 1) => Ok(readable_diff(&String::from_utf8_lossy(&out.stdout))),
        _ => Err(WorkflowError::Io(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        )),
    }
}

/// `git diff` as a person reads it: the changed lines with their context, without git's headers
/// (which name HaryX's own file paths). Hunks after the first are parted by a `…` line.
fn readable_diff(diff: &str) -> String {
    let mut out = String::new();
    let mut hunks = 0;
    let mut in_hunk = false;
    for line in diff.lines() {
        if line.starts_with("@@") {
            hunks += 1;
            in_hunk = true;
            if hunks > 1 {
                out.push_str("…\n");
            }
            continue;
        }
        // Everything before the first hunk is git's header (diff --git, index, ---, +++).
        if !in_hunk || line.starts_with("\\ No newline") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// After a sync: every applied workflow is linked again, so an agent installed since gets it (the
/// applied copy, never the vault's text). With `vault` (only after a sync that merged), one whose
/// folder left the vault is removed here; without it nothing is removed, so an unmounted drive or
/// a failed sync never drops an approval. Returns the names removed.
pub fn upkeep(vault: Option<&Path>, store: &BrainStore, env: &AgentEnv) -> Vec<String> {
    let mut removed = Vec::new();
    for (name, applied) in store.state().workflows {
        let gone =
            vault.is_some_and(|v| v.join(".git").is_dir() && !folder(v, &name).join(FILE).exists());
        if gone {
            if remove(store, env, &name).is_ok() {
                removed.push(name);
            }
            continue;
        }
        let report = agents::link_skill(env, &name, &applied_dir(store, &name));
        if report.linked != applied.agents_linked || report.skipped != applied.agents_skipped {
            // Only the agents: an apply that ran meanwhile keeps its own hash.
            let _ = store.update_state(|s| {
                if let Some(a) = s.workflows.get_mut(&name) {
                    a.agents_linked = report.linked;
                    a.agents_skipped = report.skipped;
                }
            });
        }
    }
    removed
}
