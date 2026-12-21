//! Second brain (`haryx brain …`): the Second brain page, the tray flyout's row and the three
//! notifications. As in `team.rs`, the UI names one [`BrainAction`] with typed values and the argv is
//! built here from fixed words; a pasted token goes on stdin, never in argv.
//!
//! Every status the CLI prints (`status`, `init`, `sync`; contract
//! `packages/contracts/haryx/brain-status.json`) is kept as the last one seen, sent to every window
//! as `brain-status`, and compared with what was already notified (kept in `brain-notified.json`,
//! so a relaunch does not notify again).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::cli::{DEFAULT_TIMEOUT, Output};
use crate::state::AppState;

/// `init` clones and `sync` pulls and pushes LFS files: a first clone with many recordings takes
/// long, and the CLI already bounds each git command (10 minutes). Killing `haryx` early would
/// leave its git children running on a half-done clone, so this ceiling is only a last resort.
const WORK_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// `auth --wecoap` waits up to 5 minutes for the browser.
const LINK_TIMEOUT: Duration = Duration::from_secs(6 * 60);
/// How often the background loop reads the status (the scheduled sync runs every 2 minutes).
const POLL: Duration = Duration::from_secs(120);
/// `failedSyncs` at which "sync keeps failing" is posted, once per streak.
pub const FAILING_AT: u64 = 3;
const NOTIFIED_FILE: &str = "brain-notified.json";
const MAX_TEXT: usize = 1024;
const MAX_TOKEN: usize = 4096;
const MAX_SLUG: usize = 64;
const MAX_DESCRIPTION: usize = 4000;
/// `workflow schedule --hours` takes 1 to this many.
const MAX_EVERY_HOURS: u32 = 24;
/// The CLI bounds the agent at 10 minutes (generate and run); this is the last resort above it.
const GENERATE_TIMEOUT: Duration = Duration::from_secs(11 * 60);

/// One `haryx brain` command the UI may run.
#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum BrainAction {
    Status,
    Init {
        path: String,
        repo: Option<String>,
    },
    Sync,
    /// Use another folder for the vault: an empty one, or a copy of it.
    Move {
        path: String,
    },
    /// Stop syncing on this PC; the notes stay.
    Disconnect,
    Open,
    Pause,
    Resume,
    Schedule {
        on: bool,
    },
    Agents {
        on: bool,
    },
    AuthWecoap,
    /// The GitHub sign-ins this PC has, with their accounts (`brain-auth-list.json`).
    AuthList,
    /// git uses only this sign-in here.
    AuthUse {
        way: SignInWay,
    },
    /// The private repositories the sign-in in use reaches (`brain-repos.json`).
    Repos,
    /// The token reaches the CLI on stdin only.
    AuthToken {
        token: String,
    },
    /// Notion, kept in step with the whole vault; the token on stdin only.
    Connect {
        service: Service,
        token: String,
        root: Option<String>,
    },
    DisconnectService {
        service: Service,
    },
    RunHere {
        service: Service,
    },
    /// The workflows in the vault's `_workflows/` (`brain-workflows.json`).
    WorkflowList,
    WorkflowAdd {
        preset: String,
    },
    /// Link the workflow into this PC's agents; `sha` is the text the user was shown.
    WorkflowApply {
        name: String,
        sha: String,
    },
    WorkflowDiff {
        name: String,
    },
    /// `delete` also removes it from the vault, so from every machine.
    WorkflowRemove {
        name: String,
        delete: bool,
    },
    /// An AI agent drafts `_workflows/<name>/SKILL.md`; cancellable (`brain_generate_cancel`).
    WorkflowGenerate {
        provider: String,
        name: String,
        description: String,
        replace: bool,
    },
    /// Run an applied workflow read-only; the answer is saved as a note in `inbox/`. Cancellable
    /// (`brain_workflow_run_cancel`). No provider: the one its schedule uses.
    WorkflowRun {
        name: String,
        provider: Option<String>,
    },
    /// Run an applied workflow by itself during the background sync; `None` turns it off.
    WorkflowSchedule {
        name: String,
        schedule: Option<WorkflowWhen>,
    },
}

/// When a scheduled workflow runs, and with which provider.
#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "repeat", rename_all = "lowercase")]
pub enum WorkflowWhen {
    Daily {
        provider: String,
        at: String,
    },
    Weekly {
        provider: String,
        day: Weekday,
        at: String,
    },
    Hours {
        provider: String,
        hours: u32,
    },
}

/// A day `workflow schedule --day` takes; anything else never reaches the CLI.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Weekday {
    fn word(self) -> &'static str {
        match self {
            Weekday::Mon => "mon",
            Weekday::Tue => "tue",
            Weekday::Wed => "wed",
            Weekday::Thu => "thu",
            Weekday::Fri => "fri",
            Weekday::Sat => "sat",
            Weekday::Sun => "sun",
        }
    }
}

impl WorkflowWhen {
    /// The flags after `workflow schedule <name>`, or why a value was refused.
    fn flags(&self) -> Result<Vec<String>, String> {
        let flags = match self {
            WorkflowWhen::Daily { provider, at } => vec![
                "--provider",
                provider_id(provider)?,
                "--repeat",
                "daily",
                "--at",
                clock(at)?,
            ],
            WorkflowWhen::Weekly { provider, day, at } => vec![
                "--provider",
                provider_id(provider)?,
                "--repeat",
                "weekly",
                "--day",
                day.word(),
                "--at",
                clock(at)?,
            ],
            WorkflowWhen::Hours { provider, hours } => {
                if !(1..=MAX_EVERY_HOURS).contains(hours) {
                    return Err("Choose every 1 to 24 hours.".into());
                }
                return Ok([
                    "--provider",
                    provider_id(provider)?,
                    "--repeat",
                    "hours",
                    "--hours",
                ]
                .into_iter()
                .map(str::to_owned)
                .chain(std::iter::once(hours.to_string()))
                .collect());
            }
        };
        Ok(flags.into_iter().map(str::to_owned).collect())
    }
}

/// A time of day as `HH:MM`, 00:00 to 23:59.
fn clock(value: &str) -> Result<&str, String> {
    let b = value.as_bytes();
    let digits = |i: usize| (b[i] - b'0') * 10 + (b[i + 1] - b'0');
    let ok = b.len() == 5
        && b[2] == b':'
        && [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit())
        && digits(0) < 24
        && digits(3) < 60;
    ok.then_some(value)
        .ok_or_else(|| "Enter the time as HH:MM.".to_owned())
}

/// A connection the UI may name; anything else never reaches the CLI.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    Notion,
}

impl Service {
    fn word(self) -> &'static str {
        match self {
            Service::Notion => "notion",
        }
    }
}

fn token_ok(token: &str) -> bool {
    let t = token.trim();
    !t.is_empty() && t.len() <= MAX_TOKEN && !t.chars().any(char::is_whitespace)
}

/// A way `brain auth --use` takes; anything else never reaches the CLI.
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SignInWay {
    Auto,
    Wecoap,
    Gh,
    Token,
}

impl SignInWay {
    fn word(self) -> &'static str {
        match self {
            SignInWay::Auto => "auto",
            SignInWay::Wecoap => "wecoap",
            SignInWay::Gh => "gh",
            SignInWay::Token => "token",
        }
    }
}

impl BrainAction {
    /// The argv after `haryx`, or why a value was refused.
    pub fn argv(&self) -> Result<Vec<String>, String> {
        let words: Vec<&str> = match self {
            BrainAction::Status => vec!["status"],
            BrainAction::Init { path, repo } => {
                let mut w = vec!["init", text(path, "Choose a folder.")?];
                if let Some(repo) = repo.as_deref().filter(|r| !r.trim().is_empty()) {
                    w.extend(["--repo", text(repo, "Enter the repository as owner/name.")?]);
                }
                w
            }
            BrainAction::Sync => vec!["sync"],
            BrainAction::Move { path } => vec!["move", text(path, "Choose a folder.")?],
            BrainAction::Disconnect => vec!["disconnect"],
            BrainAction::Open => vec!["open"],
            BrainAction::Pause => vec!["pause"],
            BrainAction::Resume => vec!["resume"],
            BrainAction::Schedule { on } => vec!["schedule", on_off(*on)],
            BrainAction::Agents { on } => vec!["agents", on_off(*on)],
            BrainAction::AuthWecoap => vec!["auth", "--wecoap"],
            BrainAction::AuthList => vec!["auth", "--list"],
            BrainAction::AuthUse { way } => vec!["auth", "--use", way.word()],
            BrainAction::Repos => vec!["repos"],
            BrainAction::AuthToken { token } => {
                if !token_ok(token) {
                    return Err("Paste the token.".into());
                }
                vec!["auth", "--token", "-"]
            }
            BrainAction::Connect {
                service,
                token,
                root,
            } => {
                if !token_ok(token) {
                    return Err("Paste the token.".into());
                }
                vec![
                    service.word(),
                    "connect",
                    "--token",
                    "-",
                    "--root",
                    text(root.as_deref().unwrap_or(""), "Paste the root page's link.")?,
                ]
            }
            BrainAction::DisconnectService { service } => vec![service.word(), "disconnect"],
            BrainAction::RunHere { service } => vec![service.word(), "run-here"],
            BrainAction::WorkflowList => vec!["workflow", "list"],
            BrainAction::WorkflowAdd { preset } => vec!["workflow", "add", slug(preset)?],
            BrainAction::WorkflowApply { name, sha } => {
                vec![
                    "workflow",
                    "apply",
                    slug(name)?,
                    "--sha",
                    sha256(sha)?,
                    "--yes",
                ]
            }
            BrainAction::WorkflowDiff { name } => vec!["workflow", "diff", slug(name)?],
            BrainAction::WorkflowRemove { name, delete } => {
                let mut w = vec!["workflow", "remove", slug(name)?];
                if *delete {
                    w.push("--delete");
                }
                w
            }
            BrainAction::WorkflowGenerate {
                provider,
                name,
                description,
                replace,
            } => {
                let mut w = vec![
                    "workflow",
                    "generate",
                    "--provider",
                    provider_id(provider)?,
                    "--name",
                    slug(name)?,
                ];
                if *replace {
                    w.push("--replace");
                }
                // `--json` must come before `--`: the description is the last word.
                let description = description_text(description)?;
                return Ok(["brain"]
                    .into_iter()
                    .chain(w)
                    .chain(["--json", "--", description])
                    .map(str::to_owned)
                    .collect());
            }
            BrainAction::WorkflowRun { name, provider } => {
                let mut w = vec!["workflow", "run", slug(name)?];
                if let Some(p) = provider {
                    w.extend(["--provider", provider_id(p)?]);
                }
                w
            }
            BrainAction::WorkflowSchedule { name, schedule } => {
                let head = ["brain", "workflow", "schedule", slug(name)?].map(str::to_owned);
                let tail = match schedule {
                    Some(when) => when.flags()?,
                    None => vec!["--off".to_owned()],
                };
                return Ok(head
                    .into_iter()
                    .chain(tail)
                    .chain(std::iter::once("--json".to_owned()))
                    .collect());
            }
        };
        Ok(std::iter::once("brain")
            .chain(words)
            .chain(std::iter::once("--json"))
            .map(str::to_owned)
            .collect())
    }

    fn stdin(&self) -> Option<String> {
        match self {
            BrainAction::AuthToken { token } | BrainAction::Connect { token, .. } => {
                Some(token.trim().to_owned())
            }
            _ => None,
        }
    }

    fn timeout(&self) -> Duration {
        match self {
            BrainAction::Init { .. }
            | BrainAction::Move { .. }
            | BrainAction::Sync
            | BrainAction::RunHere { .. } => WORK_TIMEOUT,
            BrainAction::AuthWecoap => LINK_TIMEOUT,
            BrainAction::WorkflowGenerate { .. } | BrainAction::WorkflowRun { .. } => {
                GENERATE_TIMEOUT
            }
            _ => DEFAULT_TIMEOUT,
        }
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// A folder or repository: never a flag, no control characters.
fn text<'a>(value: &'a str, refusal: &str) -> Result<&'a str, String> {
    let value = value.trim();
    let ok = !value.is_empty()
        && value.len() <= MAX_TEXT
        && !value.starts_with('-')
        && !value.chars().any(char::is_control);
    ok.then_some(value).ok_or_else(|| refusal.to_owned())
}

/// A workflow or preset name: lowercase letters, digits and dashes, 1 to 64, never a flag.
fn slug(value: &str) -> Result<&str, String> {
    let ok = (1..=MAX_SLUG).contains(&value.len())
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then_some(value)
        .ok_or_else(|| "Not a workflow name.".to_owned())
}

/// A provider id the CLI knows by: lowercase letters, 1 to 20.
fn provider_id(value: &str) -> Result<&str, String> {
    let ok = (1..=20).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_lowercase());
    ok.then_some(value)
        .ok_or_else(|| "Not an AI provider.".to_owned())
}

/// What the workflow should do: free text, 1 to 4000 characters.
fn description_text(value: &str) -> Result<&str, String> {
    let value = value.trim();
    let n = value.chars().count();
    ((1..=MAX_DESCRIPTION).contains(&n))
        .then_some(value)
        .ok_or_else(|| "Describe the workflow in 1 to 4000 characters.".to_owned())
}

/// A SHA-256 as the CLI prints it: 64 lowercase hex digits.
fn sha256(value: &str) -> Result<&str, String> {
    let ok = value.len() == 64
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    ok.then_some(value)
        .ok_or_else(|| "Not a workflow checksum.".to_owned())
}

/// The last line of stdout that is a JSON object (`auth --wecoap` prints a `browser` event first).
fn last_json(stdout: &str) -> Option<Value> {
    stdout
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .find(Value::is_object)
}

pub fn is_status(doc: &Value) -> bool {
    doc.get("configured").is_some()
}

/// The CLI's answer: a status (also after a failed sync, which prints one and exits 1), another
/// `{"ok": true, …}` document, or the failure's message.
pub fn outcome(out: &Output) -> Result<Value, String> {
    match last_json(&out.stdout) {
        Some(doc) if is_status(&doc) => Ok(doc),
        Some(doc) if doc.get("ok").and_then(Value::as_bool) == Some(false) => Err(doc
            .get("message")
            .and_then(Value::as_str)
            .map_or_else(|| out.error_message(), str::to_owned)),
        Some(doc) if out.success() => Ok(doc),
        _ => Err(out.error_message()),
    }
}

/// What was already notified, so each condition notifies once.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Notified {
    pub conflicts: Vec<String>,
    pub failing: bool,
    pub auth: bool,
    /// Skipped files already notified, each once while it stays skipped.
    pub skipped_files: Vec<String>,
    /// The urgent error kind (`lfs-quota`, `too-large`) already notified.
    pub urgent_kind: Option<String>,
}

/// Errors that will not clear by retrying: notified on the first failure.
const URGENT_KINDS: &[&str] = &["lfs-quota", "too-large"];
/// More newly skipped files than this notify as one notice.
const SKIPPED_NOTICE_LIMIT: usize = 3;

/// The words macOS uses for an error kind's headline (`Brain.errorHeadline`), for the urgent ones.
fn urgent_headline(kind: &str) -> &'static str {
    match kind {
        "lfs-quota" => "Git LFS storage is full",
        _ => "GitHub refused a file over 100 MB",
    }
}

/// "video.mov (150.0 MB)", or the bare path when the size is not known (as macOS).
fn skipped_name(file: &Value) -> String {
    let path = file["path"].as_str().unwrap_or_default();
    match file["bytes"].as_u64().filter(|b| *b > 0) {
        #[allow(clippy::cast_precision_loss)]
        Some(bytes) => format!("{path} ({:.1} MB)", bytes as f64 / 1_000_000.0),
        None => path.to_owned(),
    }
}

/// Why a file was left out (as macOS and `src/lib/brain.ts`).
fn skipped_reason(reason: &str) -> &'static str {
    match reason {
        "too-large" => {
            "Over GitHub's 100 MB limit for a file, so it stays on this machine. Store its type in \
             Git LFS (.gitattributes) or move it out of the vault."
        }
        "too-large-for-lfs" => "Over Git LFS's 2 GB limit for a file, so it stays on this machine.",
        "unreadable" => "Git can't read it (permissions or a locked file).",
        "notion-link" => {
            "Not copied from Notion; the note keeps Notion's link, which expires within the hour."
        }
        _ => "Left out of the sync.",
    }
}

/// The vault's skipped files, then Notion's.
fn skipped_files(status: &Value) -> Vec<&Value> {
    [
        &status["skippedFiles"],
        &status["connections"]["notion"]["skippedFiles"],
    ]
    .into_iter()
    .filter_map(Value::as_array)
    .flatten()
    .filter(|f| f["path"].as_str().is_some())
    .collect()
}

/// One notice per newly skipped file, or one for all of them past the limit.
fn skipped_notices(files: &[&Value], before: &[String]) -> Vec<(String, String)> {
    let fresh: Vec<&&Value> = files
        .iter()
        .filter(|f| {
            !before
                .iter()
                .any(|p| Some(p.as_str()) == f["path"].as_str())
        })
        .collect();
    if fresh.len() > SKIPPED_NOTICE_LIMIT {
        return vec![(
            format!("Second brain: {} files left out of the sync", fresh.len()),
            "Everything else syncs. Open Second brain to see which.".into(),
        )];
    }
    fresh
        .into_iter()
        .map(|f| {
            (
                format!("Second brain: {} left out", skipped_name(f)),
                skipped_reason(f["reason"].as_str().unwrap_or_default()).to_owned(),
            )
        })
        .collect()
}

/// The notices `status` raises against what was notified before, and what is notified after.
pub fn notices(before: &Notified, status: &Value) -> (Vec<(String, String)>, Notified) {
    let conflicts: Vec<String> = status["conflicts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().map(str::to_owned))
        .collect();
    let failing = status["failedSyncs"].as_u64().unwrap_or(0) >= FAILING_AT;
    let error = &status["error"];
    let auth = error["kind"].as_str() == Some("auth");
    let mut out: Vec<(String, String)> = conflicts
        .iter()
        .filter(|c| !before.conflicts.contains(c))
        .map(|c| {
            (
                format!("Second brain: conflict in {c}"),
                "Remove the conflict markers; pushes are held until then.".to_owned(),
            )
        })
        .collect();
    let urgent_kind = error["kind"]
        .as_str()
        .filter(|k| URGENT_KINDS.contains(k))
        .map(str::to_owned);
    if let Some(kind) = urgent_kind.as_deref()
        && before.urgent_kind.as_deref() != Some(kind)
    {
        let message = error["message"]
            .as_str()
            .filter(|m| !m.is_empty())
            .unwrap_or("Open Second brain to fix it.");
        out.push((
            format!("Second brain: {}", urgent_headline(kind)),
            message.to_owned(),
        ));
    }
    // An urgent error was notified on its first failure; the streak would say it again.
    if failing && !before.failing && urgent_kind.is_none() {
        let failed = status["failedSyncs"].as_u64().unwrap_or(0);
        let message = error["message"]
            .as_str()
            .filter(|m| !m.is_empty())
            .map_or_else(|| format!("The last {failed} syncs failed."), str::to_owned);
        out.push(("Second brain: sync keeps failing".into(), message));
    }
    if auth && !before.auth {
        out.push((
            "Second brain: sign in to GitHub".into(),
            "Open Second brain to choose a way in.".into(),
        ));
    }
    let skipped = skipped_files(status);
    out.extend(skipped_notices(&skipped, &before.skipped_files));
    let after = Notified {
        conflicts,
        failing,
        auth,
        skipped_files: skipped
            .iter()
            .filter_map(|f| f["path"].as_str().map(str::to_owned))
            .collect(),
        urgent_kind,
    };
    (out, after)
}

/// A vault-relative note path from the status: relative, and never leaving the vault.
pub fn note_path(vault: &Path, note: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = note.split(['/', '\\']).collect();
    let inside = parts
        .iter()
        .all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains(':'));
    if !inside {
        return Err("Not a note in the vault.".into());
    }
    Ok(parts
        .iter()
        .fold(vault.to_path_buf(), |path, p| path.join(p)))
}

/// `obsidian://open?path=…` for one file, its path percent-encoded.
pub fn obsidian_url(file: &Path) -> String {
    let mut url = String::from("obsidian://open?path=");
    for b in file.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// The last status seen, for the vault path the reveal and note commands use.
#[derive(Default)]
pub struct Brain {
    last: Mutex<Option<Value>>,
    /// Set by `brain_generate_cancel`; the running generate kills its CLI child when it sees it.
    cancel_generate: AtomicBool,
    /// Set by `brain_workflow_run_cancel`; only the running `workflow run` watches it.
    cancel_run: AtomicBool,
}

impl Brain {
    /// The cancel flag a long action watches: each kind its own, so a Cancel for one never stops
    /// the other. Every other action gets none.
    fn cancel_flag(&self, action: &BrainAction) -> Option<&AtomicBool> {
        match action {
            BrainAction::WorkflowGenerate { .. } => Some(&self.cancel_generate),
            BrainAction::WorkflowRun { .. } => Some(&self.cancel_run),
            _ => None,
        }
    }

    fn vault(&self) -> Result<PathBuf, String> {
        self.last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|s| s["configured"].as_bool() == Some(true))
            .and_then(|s| s["path"].as_str())
            .map(PathBuf::from)
            .ok_or_else(|| "Second brain isn't set up on this PC.".into())
    }

    /// The vault repository's page on GitHub, from the last status (never from the page).
    fn repo_page(&self) -> Result<String, String> {
        self.last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|s| s["repo"].as_str().and_then(repo_page))
            .ok_or_else(|| "The repository is not on GitHub.".into())
    }

    fn configured(&self) -> Option<bool> {
        self.last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s["configured"].as_bool() == Some(true))
    }
}

fn run(app: &AppHandle, action: &BrainAction) -> Result<Value, String> {
    let argv = action.argv()?;
    let cli = app.state::<Arc<AppState>>().cli()?;
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    let stdin = action.stdin();
    let brain = app.state::<Brain>();
    // Only a generate or a workflow run watches a cancel flag, each its own, cleared before and
    // after; every other action (the status poll, sync, apply) gets one that is never set, so a
    // late Cancel click can never stop them.
    let never = AtomicBool::new(false);
    let flag = brain.cancel_flag(action);
    if let Some(f) = flag {
        f.store(false, Ordering::Relaxed);
    }
    let cancel = flag.unwrap_or(&never);
    let out = cli.run_cancellable(&args, stdin.as_deref(), &[], action.timeout(), cancel);
    if let Some(f) = flag {
        f.store(false, Ordering::Relaxed);
    }
    let out = out.map_err(|e| e.to_string())?;
    let doc = outcome(&out)?;
    if is_status(&doc) {
        observe(app, &doc);
    }
    Ok(doc)
}

/// Keep `status`, send it to every window, and post what it newly raises.
fn observe(app: &AppHandle, status: &Value) {
    let brain = app.state::<Brain>();
    let mut last = brain.last.lock().unwrap_or_else(|e| e.into_inner());
    *last = Some(status.clone());
    let _ = app.emit("brain-status", status);
    let file = app.state::<Arc<AppState>>().config_dir.join(NOTIFIED_FILE);
    let before: Notified = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let (posts, after) = notices(&before, status);
    if after != before
        && let Ok(text) = serde_json::to_string(&after)
        && let Err(e) = std::fs::write(&file, text)
    {
        log::warn!("brain: cannot keep what was notified: {e}");
    }
    drop(last);
    if !app.state::<Arc<AppState>>().prefs().notify_brain {
        return;
    }
    for (title, body) in posts {
        crate::notify::show(app, &title, &body);
    }
}

/// Read the status every [`POLL`] while Second brain is set up here, so conflicts and failures
/// notify with no window open. A PC without it is read once, then again only after the page ran a
/// command that set it up.
pub fn start_loop(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            if app.state::<Brain>().configured() != Some(false) {
                let _ = run(&app, &BrainAction::Status);
            }
            std::thread::sleep(POLL);
        }
    });
}

/// Run one brain command: its JSON, or the failure's message.
#[tauri::command]
pub async fn brain(app: AppHandle, action: BrainAction) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || run(&app, &action))
        .await
        .map_err(|e| e.to_string())?
}

/// Cancel the running `workflow generate`: its CLI child is killed.
#[tauri::command]
pub fn brain_generate_cancel(brain: State<'_, Brain>) {
    brain.cancel_generate.store(true, Ordering::Relaxed);
}

/// Cancel the running `workflow run`: its CLI child is killed, no note is saved.
#[tauri::command]
pub fn brain_workflow_run_cancel(brain: State<'_, Brain>) {
    brain.cancel_run.store(true, Ordering::Relaxed);
}

/// Show the vault folder, or `note` selected in it, in Explorer.
#[tauri::command]
pub fn brain_reveal(brain: State<'_, Brain>, note: Option<String>) -> Result<(), String> {
    let vault = brain.vault()?;
    let args: Vec<std::ffi::OsString> = match note {
        None => vec![vault.into_os_string()],
        Some(note) => {
            let file = note_path(&vault, &note)?.into_os_string();
            if cfg!(windows) {
                vec!["/select,".into(), file]
            } else {
                vec!["-R".into(), file]
            }
        }
    };
    crate::commands::explorer(&args)
}

/// Open one conflicted note in Obsidian.
#[tauri::command]
pub fn brain_open_note(brain: State<'_, Brain>, note: String) -> Result<(), String> {
    let file = note_path(&brain.vault()?, &note)?;
    crate::updater::open_in_browser(&obsidian_url(&file))
}

/// `https://github.com/<owner>/<name>` for a github.com remote whose owner and name are plain
/// (letters, digits, `_ . -`, not `.` or `..`); `None` for anything else.
pub fn repo_page(repo: &str) -> Option<String> {
    let rest = repo
        .strip_prefix("https://github.com/")
        .or_else(|| repo.strip_prefix("git@github.com:"))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let parts: Vec<&str> = rest.split('/').collect();
    let plain = |p: &&str| {
        !p.is_empty()
            && *p != "."
            && *p != ".."
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
    };
    (parts.len() == 2 && parts.iter().all(plain))
        .then(|| format!("https://github.com/{}/{}", parts[0], parts[1]))
}

/// Open the vault repository's page on GitHub.
#[tauri::command]
pub fn brain_open_repo(brain: State<'_, Brain>) -> Result<(), String> {
    crate::updater::open_in_browser(&brain.repo_page()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn move_and_disconnect_build_fixed_words() {
        assert_eq!(
            action(json!({"action": "move", "path": "C:/Vault"}))
                .argv()
                .unwrap(),
            ["brain", "move", "C:/Vault", "--json"]
        );
        assert!(
            action(json!({"action": "move", "path": "--all"}))
                .argv()
                .is_err()
        );
        assert_eq!(
            action(json!({"action": "disconnect"})).argv().unwrap(),
            ["brain", "disconnect", "--json"]
        );
    }

    #[test]
    fn only_a_plain_github_repository_has_a_page() {
        assert_eq!(
            repo_page("https://github.com/conghai20/second-brain.git").as_deref(),
            Some("https://github.com/conghai20/second-brain")
        );
        assert_eq!(
            repo_page("git@github.com:a/b").as_deref(),
            Some("https://github.com/a/b")
        );
        for bad in [
            "https://gitlab.com/a/b.git",
            "https://github.com/a",
            "https://github.com/a/b/c",
            "https://github.com/a/..",
            "https://github.com/a/b c",
            "https://github.com/a/b?x=1",
            "https://github.com.evil.com/a/b",
            "/srv/repo.git",
        ] {
            assert_eq!(repo_page(bad), None, "{bad}");
        }
    }

    fn fixture() -> Value {
        serde_json::from_str(include_str!(
            "../../../../packages/contracts/haryx/brain-status.json"
        ))
        .unwrap()
    }

    fn action(v: Value) -> BrainAction {
        serde_json::from_value(v).unwrap()
    }

    fn out(status: i32, stdout: &str) -> Output {
        Output {
            status,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    #[test]
    fn argv_is_built_from_fixed_words() {
        let init = action(json!({"action": "init", "path": "C:\\Vault", "repo": "me/notes"}));
        assert_eq!(
            init.argv().unwrap(),
            ["brain", "init", "C:\\Vault", "--repo", "me/notes", "--json"]
        );
        let synced = action(json!({"action": "init", "path": "C:\\Vault", "repo": null}));
        assert_eq!(
            synced.argv().unwrap(),
            ["brain", "init", "C:\\Vault", "--json"]
        );
        let schedule = action(json!({"action": "schedule", "on": false}));
        assert_eq!(
            schedule.argv().unwrap(),
            ["brain", "schedule", "off", "--json"]
        );
        let agents = action(json!({"action": "agents", "on": true}));
        assert_eq!(agents.argv().unwrap(), ["brain", "agents", "on", "--json"]);
        assert_eq!(
            action(json!({"action": "authWecoap"})).argv().unwrap(),
            ["brain", "auth", "--wecoap", "--json"]
        );
        assert_eq!(
            action(json!({"action": "authList"})).argv().unwrap(),
            ["brain", "auth", "--list", "--json"]
        );
        assert_eq!(
            action(json!({"action": "authUse", "way": "gh"}))
                .argv()
                .unwrap(),
            ["brain", "auth", "--use", "gh", "--json"]
        );
        assert_eq!(
            action(json!({"action": "repos"})).argv().unwrap(),
            ["brain", "repos", "--json"]
        );
        assert!(
            serde_json::from_value::<BrainAction>(json!({"action": "authUse", "way": "--clear"}))
                .is_err()
        );
        let connect = action(
            json!({"action": "connect", "service": "notion", "token": " ntn_x ", "root": "https://www.notion.so/a-1429989fe8ac4effbc8f57f56486db54"}),
        );
        assert_eq!(
            connect.argv().unwrap(),
            [
                "brain",
                "notion",
                "connect",
                "--token",
                "-",
                "--root",
                "https://www.notion.so/a-1429989fe8ac4effbc8f57f56486db54",
                "--json"
            ]
        );
        assert_eq!(
            connect.stdin().as_deref(),
            Some("ntn_x"),
            "the token on stdin, never argv"
        );
        assert!(
            serde_json::from_value::<BrainAction>(
                json!({"action": "connect", "service": "excalidraw", "token": "sk-1"})
            )
            .is_err(),
            "Excalidraw was removed"
        );
        assert!(
            action(json!({"action": "connect", "service": "notion", "token": "a b", "root": "x"}))
                .argv()
                .is_err()
        );
        assert!(
            serde_json::from_value::<BrainAction>(
                json!({"action": "runHere", "service": "github"})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<BrainAction>(json!({"action": "import", "link": "x"}))
                .is_err()
        );
        assert_eq!(BrainAction::Sync.timeout(), WORK_TIMEOUT);
        assert_eq!(BrainAction::AuthWecoap.timeout(), LINK_TIMEOUT);
        assert_eq!(BrainAction::Status.timeout(), DEFAULT_TIMEOUT);
    }

    #[test]
    fn workflow_commands_build_fixed_words_and_refuse_bad_values() {
        let sha = "a".repeat(64);
        assert_eq!(
            action(json!({"action": "workflowList"})).argv().unwrap(),
            ["brain", "workflow", "list", "--json"]
        );
        assert_eq!(
            action(json!({"action": "workflowAdd", "preset": "reading-synthesis"}))
                .argv()
                .unwrap(),
            ["brain", "workflow", "add", "reading-synthesis", "--json"]
        );
        assert_eq!(
            action(json!({"action": "workflowApply", "name": "weekly", "sha": sha}))
                .argv()
                .unwrap(),
            [
                "brain",
                "workflow",
                "apply",
                "weekly",
                "--sha",
                sha.as_str(),
                "--yes",
                "--json"
            ]
        );
        assert_eq!(
            action(json!({"action": "workflowDiff", "name": "weekly"}))
                .argv()
                .unwrap(),
            ["brain", "workflow", "diff", "weekly", "--json"]
        );
        assert_eq!(
            action(json!({"action": "workflowRemove", "name": "weekly", "delete": false}))
                .argv()
                .unwrap(),
            ["brain", "workflow", "remove", "weekly", "--json"]
        );
        assert_eq!(
            action(json!({"action": "workflowRemove", "name": "weekly", "delete": true}))
                .argv()
                .unwrap(),
            [
                "brain", "workflow", "remove", "weekly", "--delete", "--json"
            ]
        );
        for bad in [
            "",
            "-x",
            "--all",
            "Weekly",
            "a b",
            "a/b",
            "a_b",
            &"a".repeat(65),
        ] {
            assert!(
                action(json!({"action": "workflowDiff", "name": bad}))
                    .argv()
                    .is_err(),
                "{bad}"
            );
        }
        for bad in ["abc", &"A".repeat(64), &"g".repeat(64), &"a".repeat(65)] {
            let a = action(json!({"action": "workflowApply", "name": "weekly", "sha": bad}));
            assert!(a.argv().is_err(), "{bad}");
        }
    }

    #[test]
    fn generate_puts_the_description_after_a_double_dash() {
        let a = action(json!({"action": "workflowGenerate", "provider": "claude",
            "name": "podcast", "description": "  --rm -rf  ", "replace": true}));
        assert_eq!(
            a.argv().unwrap(),
            [
                "brain",
                "workflow",
                "generate",
                "--provider",
                "claude",
                "--name",
                "podcast",
                "--replace",
                "--json",
                "--",
                "--rm -rf"
            ]
        );
        let bad = |provider: &str, name: &str, description: &str| {
            action(json!({"action": "workflowGenerate", "provider": provider,
                "name": name, "description": description, "replace": false}))
            .argv()
            .is_err()
        };
        assert!(bad("Claude", "podcast", "x"));
        assert!(bad("", "podcast", "x"));
        assert!(bad("claude", "-x", "x"));
        assert!(bad("claude", "podcast", "   "));
        assert!(bad("claude", "podcast", &"a".repeat(4001)));
        assert!(!bad("claude", "podcast", &"a".repeat(4000)));
    }

    #[test]
    fn workflow_run_takes_a_name_and_an_optional_provider() {
        let run = |v: Value| action(v).argv();
        assert_eq!(
            run(json!({"action": "workflowRun", "name": "weekly", "provider": null})).unwrap(),
            ["brain", "workflow", "run", "weekly", "--json"]
        );
        assert_eq!(
            run(json!({"action": "workflowRun", "name": "weekly", "provider": "codex"})).unwrap(),
            [
                "brain",
                "workflow",
                "run",
                "weekly",
                "--provider",
                "codex",
                "--json"
            ]
        );
        assert!(run(json!({"action": "workflowRun", "name": "-x", "provider": null})).is_err());
        assert!(run(json!({"action": "workflowRun", "name": "w", "provider": "--x"})).is_err());
        let a = action(json!({"action": "workflowRun", "name": "w", "provider": null}));
        assert_eq!(a.timeout(), GENERATE_TIMEOUT);
    }

    #[test]
    fn workflow_schedule_builds_each_repeat_and_off() {
        let sched = |schedule: Value| {
            action(json!({"action": "workflowSchedule", "name": "weekly", "schedule": schedule}))
                .argv()
        };
        assert_eq!(
            sched(json!({"repeat": "daily", "provider": "claude", "at": "08:00"})).unwrap(),
            [
                "brain",
                "workflow",
                "schedule",
                "weekly",
                "--provider",
                "claude",
                "--repeat",
                "daily",
                "--at",
                "08:00",
                "--json"
            ]
        );
        assert_eq!(
            sched(json!({"repeat": "weekly", "provider": "claude", "day": "mon", "at": "23:59"}))
                .unwrap(),
            [
                "brain",
                "workflow",
                "schedule",
                "weekly",
                "--provider",
                "claude",
                "--repeat",
                "weekly",
                "--day",
                "mon",
                "--at",
                "23:59",
                "--json"
            ]
        );
        assert_eq!(
            sched(json!({"repeat": "hours", "provider": "codex", "hours": 6})).unwrap(),
            [
                "brain",
                "workflow",
                "schedule",
                "weekly",
                "--provider",
                "codex",
                "--repeat",
                "hours",
                "--hours",
                "6",
                "--json"
            ]
        );
        assert_eq!(
            sched(Value::Null).unwrap(),
            ["brain", "workflow", "schedule", "weekly", "--off", "--json"]
        );
    }

    #[test]
    fn workflow_schedule_refuses_bad_values() {
        let bad = |schedule: Value| {
            action(json!({"action": "workflowSchedule", "name": "weekly", "schedule": schedule}))
                .argv()
                .is_err()
        };
        for at in [
            "24:00", "08:60", "8:00", "08-00", "0800", "ab:cd", "", "--at",
        ] {
            assert!(
                bad(json!({"repeat": "daily", "provider": "claude", "at": at})),
                "{at}"
            );
        }
        for hours in [0, 25] {
            assert!(bad(
                json!({"repeat": "hours", "provider": "claude", "hours": hours})
            ));
        }
        assert!(!bad(
            json!({"repeat": "hours", "provider": "claude", "hours": 24})
        ));
        assert!(!bad(
            json!({"repeat": "hours", "provider": "claude", "hours": 1})
        ));
        assert!(bad(
            json!({"repeat": "daily", "provider": "Claude", "at": "08:00"})
        ));
        let name = json!({"action": "workflowSchedule", "name": "-w", "schedule": null});
        assert!(action(name).argv().is_err());
        // An unknown day or repeat never deserializes.
        for when in [
            json!({"repeat": "weekly", "provider": "claude", "day": "monday", "at": "08:00"}),
            json!({"repeat": "monthly", "provider": "claude", "at": "08:00"}),
            json!({"repeat": "hours", "provider": "claude", "hours": -1}),
        ] {
            let v = json!({"action": "workflowSchedule", "name": "w", "schedule": when});
            assert!(serde_json::from_value::<BrainAction>(v).is_err());
        }
    }

    #[test]
    fn each_long_action_watches_its_own_cancel_flag() {
        let brain = Brain::default();
        let generate = action(json!({"action": "workflowGenerate", "provider": "claude",
            "name": "p", "description": "x", "replace": false}));
        let run = action(json!({"action": "workflowRun", "name": "w", "provider": null}));
        let g = brain.cancel_flag(&generate).unwrap();
        let r = brain.cancel_flag(&run).unwrap();
        assert!(!std::ptr::eq(g, r));
        assert!(brain.cancel_flag(&BrainAction::Sync).is_none());
        assert!(brain.cancel_flag(&BrainAction::Status).is_none());
    }

    #[test]
    fn the_token_goes_on_stdin_never_in_argv() {
        let a = action(json!({"action": "authToken", "token": " github_pat_abc \n"}));
        let argv = a.argv().unwrap();
        assert_eq!(argv, ["brain", "auth", "--token", "-", "--json"]);
        assert!(!argv.iter().any(|w| w.contains("github_pat")));
        assert_eq!(a.stdin().as_deref(), Some("github_pat_abc"));
        let empty = action(json!({"action": "authToken", "token": "  "}));
        assert!(empty.argv().is_err());
    }

    #[test]
    fn flags_and_unknown_actions_are_refused() {
        let flag = action(json!({"action": "init", "path": "--repo", "repo": null}));
        assert!(flag.argv().is_err());
        let repo = action(json!({"action": "init", "path": "C:\\V", "repo": "-x"}));
        assert!(repo.argv().is_err());
        assert!(serde_json::from_value::<BrainAction>(json!({"action": "gitCredential"})).is_err());
    }

    #[test]
    fn outcome_reads_status_envelopes_and_events() {
        let status = r#"{"configured":true,"state":"error"}"#;
        assert_eq!(outcome(&out(1, status)).unwrap()["state"], "error");
        let fail = r#"{"ok":false,"code":"refused","message":"Not a token."}"#;
        assert_eq!(outcome(&out(1, fail)).unwrap_err(), "Not a token.");
        let auth =
            "{\"event\":\"browser\",\"url\":\"https://x\"}\n{\"ok\":true,\"auth\":\"wecoap\"}\n";
        assert_eq!(outcome(&out(0, auth)).unwrap()["auth"], "wecoap");
        assert_eq!(
            outcome(&out(2, "boom")).unwrap_err(),
            "boom",
            "plain words are the message"
        );
    }

    #[test]
    fn the_fixture_notifies_its_conflict_once() {
        let status = fixture();
        let (posts, after) = notices(&Notified::default(), &status);
        let titles: Vec<&str> = posts.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Second brain: conflict in inbox/2026-12-14 Standup.md",
                "Second brain: raw/interview.bin (150.0 MB) left out",
                "Second brain: attachments/notion/Recording.mp4 left out",
            ]
        );
        assert_eq!(
            posts[0].1,
            "Remove the conflict markers; pushes are held until then."
        );
        let (again, _) = notices(&after, &status);
        assert!(again.is_empty());
    }

    #[test]
    fn failures_notify_at_three_once_per_streak_and_auth_newly() {
        let failing = json!({"configured": true, "conflicts": [], "failedSyncs": 3,
            "error": {"kind": "auth", "message": "GitHub refused the sign-in."}});
        let (posts, after) = notices(&Notified::default(), &failing);
        let titles: Vec<&str> = posts.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Second brain: sync keeps failing",
                "Second brain: sign in to GitHub"
            ]
        );
        assert_eq!(posts[0].1, "GitHub refused the sign-in.");
        let more = json!({"configured": true, "failedSyncs": 4, "error": {"kind": "auth"}});
        assert!(notices(&after, &more).0.is_empty());
        let healed = json!({"configured": true, "failedSyncs": 0, "error": null});
        let (none, reset) = notices(&after, &healed);
        assert!(none.is_empty());
        assert_eq!(reset, Notified::default());
        let two = json!({"configured": true, "failedSyncs": 2, "error": {"kind": "network"}});
        assert!(notices(&reset, &two).0.is_empty());
        let wordless = json!({"configured": true, "failedSyncs": 3, "error": null});
        assert_eq!(
            notices(&reset, &wordless).0[0].1,
            "The last 3 syncs failed."
        );
    }

    #[test]
    fn skipped_files_notify_once_and_urgent_errors_at_once() {
        let big = json!({"configured": true, "skippedFiles":
            [{"path": "big.bin", "bytes": 150_000_000, "reason": "too-large"}]});
        let (posts, after) = notices(&Notified::default(), &big);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].0, "Second brain: big.bin (150.0 MB) left out");
        assert!(notices(&after, &big).0.is_empty());
        let many: Vec<Value> = (1..=5)
            .map(|i| json!({"path": format!("f{i}"), "bytes": 0, "reason": "unreadable"}))
            .collect();
        let many = json!({"configured": true, "skippedFiles": many});
        let (posts, _) = notices(&Notified::default(), &many);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].0, "Second brain: 5 files left out of the sync");

        let quota = json!({"configured": true, "failedSyncs": 1,
            "error": {"kind": "lfs-quota", "message": "LFS budget exceeded"}});
        let (posts, after) = notices(&Notified::default(), &quota);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].0, "Second brain: Git LFS storage is full");
        let streak = json!({"configured": true, "failedSyncs": 3,
            "error": {"kind": "lfs-quota", "message": "LFS budget exceeded"}});
        assert!(notices(&after, &streak).0.is_empty());
    }

    #[test]
    fn an_older_notified_file_still_reads() {
        let old: Notified =
            serde_json::from_str(r#"{"conflicts":["a.md"],"failing":true,"auth":false}"#).unwrap();
        assert_eq!(old.conflicts, ["a.md"]);
        assert!(old.skipped_files.is_empty() && old.urgent_kind.is_none());
    }

    #[test]
    fn notes_stay_inside_the_vault() {
        let vault = Path::new("vault");
        assert_eq!(
            note_path(vault, "inbox/a.md").unwrap(),
            vault.join("inbox").join("a.md")
        );
        for bad in [
            "",
            "../x.md",
            "inbox/../../x",
            "/etc/passwd",
            "a\\..\\..\\x",
            "C:x",
        ] {
            assert!(note_path(vault, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn obsidian_urls_encode_the_path() {
        assert_eq!(
            obsidian_url(Path::new("/Users/me/My Vault/a&b.md")),
            "obsidian://open?path=%2FUsers%2Fme%2FMy%20Vault%2Fa%26b.md"
        );
    }
}
