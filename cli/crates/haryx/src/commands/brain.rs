//! `haryx brain …`: the command side of [`haryx_core::brain`] (`docs/second-brain-plan.md`).
//!
//! `--json`: `status`, `init` and `sync` print the status contract
//! (`packages/contracts/haryx/brain-status.json`); the other verbs print `{"ok":true,…}`. Errors are
//! `{"ok":false,"code","message"}` on stdout with a non-zero exit.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use haryx_core::account::{self, Backend, SessionStore, browser};
use haryx_core::agents::env::AgentEnv;
use haryx_core::brain::auth::{self, Sources, TokenStore, Way};
use haryx_core::brain::config::BrainConfig;
use haryx_core::brain::obsidian::{self, ObsidianEnv, ObsidianState, Opened};
use haryx_core::brain::scaffold::{self, InitError};
use haryx_core::brain::status::{self, BrainStatus, Inputs, State};
use haryx_core::brain::sync::{self as brain_sync, Outcome, SyncContext};
use haryx_core::brain::{BrainStore, agents, git, schedule};
use haryx_core::keychain::Security;
use haryx_core::paths::{HostOs, PathEnv};
use haryx_core::printer::{accent, dimmed, warning};
use haryx_core::settings::{load_brain_settings, set_setting};
use haryx_core::switcher::Switcher;
use haryx_core::wake::agent;
use haryx_core::{PROG, machine};
use serde_json::{Value, json};

use super::{CommandError, guard};
use crate::cli::{BrainAction, BrainVerb};

const LINK_TIMEOUT: Duration = Duration::from_secs(300);
/// A failure whose output was already printed.
const SILENT: &str = "silent";

/// What every verb works on.
struct Ctx {
    root: PathBuf,
    path_env: PathEnv,
    store: BrainStore,
    json: bool,
}

/// A failure: its contract code and message.
struct Failure {
    code: &'static str,
    message: String,
}

fn fail(code: &'static str, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
    }
}

impl From<InitError> for Failure {
    fn from(e: InitError) -> Self {
        let code = match &e {
            InitError::Refused(_) => "refused",
            InitError::Git(g) => kind_code(&brain_sync::classify(g).kind),
            InitError::Io(_) => "io",
        };
        fail(code, e.to_string())
    }
}

impl From<haryx_core::Error> for Failure {
    fn from(e: haryx_core::Error) -> Self {
        fail("other", e.to_string())
    }
}

fn kind_code(kind: &haryx_core::brain::ErrorKind) -> &'static str {
    use haryx_core::brain::ErrorKind::*;
    match kind {
        Auth => "auth",
        LfsQuota => "lfs-quota",
        GitMissing => "git-missing",
        LfsMissing => "lfs-missing",
        Network => "network",
        Other => "other",
    }
}

pub fn run(action: &BrainAction, debug: bool) -> Result<(), CommandError> {
    if let BrainVerb::GitCredential { operation } = &action.verb {
        // git reads stdout: nothing but the answer, and never a failure exit.
        if let Ok(ctx) = context(debug, false) {
            git_credential(&ctx, operation);
        }
        return Ok(());
    }
    guard::refuse_root()?;
    let result = context(debug, action.json).and_then(|ctx| dispatch(&ctx, &action.verb));
    result.map_err(|f| {
        if f.code == SILENT {
            return CommandError::silent(1);
        }
        if action.json {
            println!(
                "{}",
                json!({"ok": false, "code": f.code, "message": f.message})
            );
            return CommandError::silent(1);
        }
        CommandError {
            message: format!("Error: {}", f.message),
            exit_code: 1,
        }
    })
}

fn context(debug: bool, json: bool) -> Result<Ctx, Failure> {
    let switcher = Switcher::from_process(debug)?;
    let root = switcher.backup_dir().to_path_buf();
    Ok(Ctx {
        store: BrainStore::at(&root),
        path_env: switcher.path_env().clone(),
        root,
        json,
    })
}

fn dispatch(ctx: &Ctx, verb: &BrainVerb) -> Result<(), Failure> {
    match verb {
        BrainVerb::Status => print_status(ctx),
        BrainVerb::Init { path, repo } => init(ctx, path, repo.as_deref()),
        BrainVerb::Sync { scheduled } => sync(ctx, *scheduled),
        BrainVerb::Open => open(ctx),
        BrainVerb::Move { path } => move_vault(ctx, path),
        BrainVerb::Disconnect => disconnect(ctx),
        BrainVerb::Schedule(state) => set_schedule(ctx, state.is_on()),
        BrainVerb::Pause => set_paused(ctx, true),
        BrainVerb::Resume => set_paused(ctx, false),
        BrainVerb::Auth {
            token_stdin,
            wecoap,
            clear,
        } => auth_verb(ctx, *token_stdin, *wecoap, *clear),
        BrainVerb::Agents(state) => set_agents(ctx, state.is_on()),
        BrainVerb::Doctor => doctor(ctx),
        BrainVerb::GitCredential { .. } => Ok(()),
    }
}

fn ok_json(extra: Value) {
    let mut out = json!({"ok": true});
    if let (Some(out), Some(extra)) = (out.as_object_mut(), extra.as_object()) {
        out.extend(extra.clone());
    }
    println!("{out}");
}

fn now_iso() -> String {
    jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

fn exe() -> Result<PathBuf, Failure> {
    Ok(scaffold::haryx_exe()?)
}

fn require_vault(config: &BrainConfig) -> Result<PathBuf, Failure> {
    config
        .path
        .clone()
        .filter(|p| p.join(".git").is_dir())
        .ok_or_else(|| {
            fail(
                "not-configured",
                format!(
                    "no second brain on this machine; set it up with '{PROG} brain init <folder>'"
                ),
            )
        })
}

// ------------------------------------------------------------------------------------------ status

fn token_store(ctx: &Ctx) -> TokenStore {
    TokenStore::at(&ctx.root, &ctx.path_env, Arc::new(Security::system()))
}

fn obsidian_env(ctx: &Ctx) -> ObsidianEnv {
    ObsidianEnv::from_process(&ctx.path_env.home)
}

fn schedule_installed(ctx: &Ctx, config: &BrainConfig) -> bool {
    match ctx.path_env.os {
        HostOs::MacOs | HostOs::Windows => agent::is_installed(&ctx.path_env.home, &schedule::JOB),
        _ => config.schedule,
    }
}

/// The way in git last used, else a cheap local guess (the WeCoAp link needs the network).
fn auth_guess(ctx: &Ctx, recorded: Option<&str>) -> String {
    if let Some(way) = recorded {
        return way.to_owned();
    }
    if token_store(ctx).get().is_some() {
        return Way::Token.as_str().into();
    }
    if auth::gh_token().is_some() {
        return Way::Gh.as_str().into();
    }
    "none".into()
}

fn current_status(ctx: &Ctx) -> BrainStatus {
    let config = ctx.store.config();
    let state = ctx.store.state();
    let obsidian = obsidian::state(&obsidian_env(ctx), config.path.as_deref());
    status::status(Inputs {
        config: &config,
        state: &state,
        repo: load_brain_settings(&ctx.root).repo,
        auth: auth_guess(ctx, state.auth.as_deref()),
        schedule_installed: schedule_installed(ctx, &config),
        obsidian,
    })
}

fn print_status(ctx: &Ctx) -> Result<(), Failure> {
    let s = current_status(ctx);
    if ctx.json {
        println!("{}", serde_json::to_string(&s).unwrap_or_default());
        return Ok(());
    }
    if !s.configured {
        match &s.repo {
            Some(repo) => println!(
                "No second brain on this machine yet. Your other machines use {}:\n  {PROG} brain init <folder>",
                accent(repo)
            ),
            None => println!(
                "No second brain yet. Choose a folder and a private GitHub repository:\n  {PROG} brain init <folder> --repo <owner/name>"
            ),
        }
        return Ok(());
    }
    let state = match s.state {
        State::Synced => accent("synced"),
        State::Syncing => "syncing".into(),
        State::Conflict => warn_text("conflict"),
        State::Paused => "paused".into(),
        State::Error => warn_text("error"),
        State::NotConfigured => "not set up".into(),
    };
    println!("Second brain  {state}");
    let field =
        |name: &str, value: String| println!("  {}  {value}", dimmed(&format!("{name:<11}")));
    field("folder", s.path.clone().unwrap_or_default());
    field("repository", s.repo.clone().unwrap_or_default());
    field(
        "last sync",
        s.last_sync_at.clone().unwrap_or_else(|| "never".into()),
    );
    field("to push", format!("{} commit(s)", s.ahead));
    field("to pull", format!("{} commit(s)", s.behind));
    field("sign-in", s.auth.clone());
    field("background", s.schedule.clone());
    field(
        "attachments",
        format!("{:.1} MB in LFS", s.lfs_bytes as f64 / 1e6),
    );
    field(
        "AI agents",
        if s.agents_linked.is_empty() {
            "not linked".into()
        } else {
            s.agents_linked.join(", ")
        },
    );
    field(
        "Obsidian",
        match s.obsidian {
            ObsidianState::Registered => "knows the vault".into(),
            ObsidianState::NotRegistered => {
                "installed; add the folder with Open folder as vault".into()
            }
            ObsidianState::NotInstalled => format!("not installed ({})", obsidian::DOWNLOAD_URL),
        },
    );
    if !s.conflicts.is_empty() {
        warning("Notes with conflict markers (pushes are held until you remove them):");
        for c in &s.conflicts {
            println!("  {c}");
        }
    }
    if let Some(e) = &s.error {
        warning(&format!("Last sync failed: {}", e.message));
        if let Some(fix) = fix_hint(kind_code(&e.kind)) {
            println!("  {}", dimmed(&fix));
        }
    }
    Ok(())
}

fn warn_text(text: &str) -> String {
    format!("\x1b[33m{text}\x1b[0m")
}

/// What the user can run to fix an error kind.
fn fix_hint(code: &str) -> Option<String> {
    match code {
        "auth" => Some(format!(
            "Sign in: 'gh auth login', or '{PROG} brain auth --token -', or '{PROG} brain auth --wecoap'"
        )),
        "git-missing" => Some(install_hint("git")),
        "lfs-missing" => Some(install_hint("git-lfs")),
        "lfs-quota" => Some(
            "GitHub refused more LFS storage: buy a data pack or remove large attachments".into(),
        ),
        "network" => Some("GitHub could not be reached; the next sync tries again".into()),
        _ => None,
    }
}

fn install_hint(tool: &str) -> String {
    match (HostOs::current(), tool) {
        (HostOs::MacOs, _) => format!("Install it: brew install {tool}"),
        (HostOs::Windows, _) => {
            "Install Git for Windows (it includes Git LFS): https://git-scm.com/download/win".into()
        }
        (_, "git") => "Install git with your package manager (apt install git)".into(),
        _ => "Install git-lfs with your package manager (apt install git-lfs), then 'git lfs install'"
            .into(),
    }
}

// -------------------------------------------------------------------------------------------- init

fn init(ctx: &Ctx, path: &Path, repo: Option<&str>) -> Result<(), Failure> {
    let synced_repo = load_brain_settings(&ctx.root).repo;
    let repo = repo.map(str::to_owned).or(synced_repo).ok_or_else(|| {
        fail(
            "refused",
            "which repository? Give --repo <owner/name> (a private GitHub repository)",
        )
    })?;
    if !git::installed() {
        return Err(fail("git-missing", install_hint("git")));
    }
    if !git::lfs_installed() {
        return Err(fail("lfs-missing", install_hint("git-lfs")));
    }
    let mut config = ctx.store.config();
    let done = scaffold::init(
        path,
        &repo,
        &config.branch,
        &exe()?,
        &machine::default_name(),
    )?;
    config.path = Some(done.path.clone());
    config.branch = done.branch.clone();
    config.paused = false;
    ctx.store.save_config(&config)?;
    ctx.store.update_state(|s| {
        s.last_sync_at = Some(now_iso());
        s.error = None;
        s.failed_syncs = 0;
    })?;
    set_setting(&ctx.root, "brain.repo", &done.repo)?;
    if !ctx.json {
        println!(
            "Second brain set up in {} ({} {}).",
            accent(&done.path.to_string_lossy()),
            if done.cloned {
                "cloned from"
            } else {
                "pushed to"
            },
            done.repo
        );
    }
    // The silent halves: `--json` answers with the status below and nothing before it.
    if let Err(f) = apply_schedule(ctx, true) {
        warning_or_quiet(
            ctx,
            &format!("Background sync not turned on: {}", f.message),
        );
    }
    if let Err(f) = apply_agents(ctx, true) {
        warning_or_quiet(ctx, &format!("AI agents not linked: {}", f.message));
    }
    if ctx.json {
        println!(
            "{}",
            serde_json::to_string(&current_status(ctx)).unwrap_or_default()
        );
    }
    Ok(())
}

fn warning_or_quiet(ctx: &Ctx, text: &str) {
    if ctx.json {
        haryx_core::printer::warning_stderr(text);
    } else {
        warning(text);
    }
}

// -------------------------------------------------------------------------------------------- sync

fn sync(ctx: &Ctx, scheduled: bool) -> Result<(), Failure> {
    let config = ctx.store.config();
    if !scheduled || config.path.is_some() {
        require_vault(&config)?;
    }
    let exe = exe()?;
    let machine = machine::default_name();
    let now = now_iso();
    let outcome = brain_sync::sync(&SyncContext {
        store: &ctx.store,
        exe: &exe,
        machine: &machine,
        now: &now,
    });
    if ctx.json {
        println!(
            "{}",
            serde_json::to_string(&current_status(ctx)).unwrap_or_default()
        );
        // The status already carries the error; exit non-zero without a second document.
        return outcome.map(|_| ()).map_err(|_| fail(SILENT, ""));
    }
    let outcome = outcome.map_err(|e| {
        let code = ctx
            .store
            .state()
            .error
            .map_or("other", |f| kind_code(&f.kind));
        fail(code, e.to_string())
    });
    if scheduled {
        // The apps read the state and notify; a scheduled run only logs.
        return outcome.map(|_| ());
    }
    match outcome? {
        Outcome::Synced => println!("Synced."),
        Outcome::Conflict(notes) => {
            warning(
                "These notes changed here and on another machine. Remove the conflict markers, then sync again:",
            );
            for n in notes {
                println!("  {n}");
            }
            println!(
                "{}",
                dimmed("Your other edits are kept here and go out with the fix.")
            );
        }
        Outcome::Busy => println!("A sync is already running."),
        Outcome::Paused => println!("Sync is paused. Run '{PROG} brain resume' to start it again."),
        Outcome::NotConfigured => {}
    }
    Ok(())
}

// ------------------------------------------------------------------------------ move, disconnect

fn move_vault(ctx: &Ctx, path: &Path) -> Result<(), Failure> {
    let mut config = ctx.store.config();
    let old = require_vault(&config)?;
    let repo = git::Git::at(&old)
        .config("remote.origin.url")
        .ok_or_else(|| fail("other", "the vault has no remote"))?;
    let done = scaffold::move_to(
        path,
        &repo,
        &config.branch,
        &exe()?,
        &machine::default_name(),
    )?;
    if done.path != old {
        let _ = scaffold::remove_helper(&git::Git::at(&old));
    }
    config.path = Some(done.path.clone());
    config.branch = done.branch;
    ctx.store.save_config(&config)?;
    ctx.store.update_state(|s| {
        s.conflicts.clear();
        s.conflict_since = None;
        s.error = None;
        s.failed_syncs = 0;
    })?;
    if ctx.json {
        println!(
            "{}",
            serde_json::to_string(&current_status(ctx)).unwrap_or_default()
        );
    } else {
        println!(
            "The vault is now {}. {} is left as it is.",
            accent(&done.path.to_string_lossy()),
            old.display()
        );
    }
    Ok(())
}

fn disconnect(ctx: &Ctx) -> Result<(), Failure> {
    let config = ctx.store.config();
    let vault = require_vault(&config)?;
    if matches!(ctx.path_env.os, HostOs::MacOs | HostOs::Windows) {
        agent::uninstall(&ctx.path_env.home, &schedule::JOB)?;
    }
    if let Ok(env) = AgentEnv::from_process() {
        agents::unlink(&env, &agents::skill_dir(&ctx.store));
    }
    let _ = scaffold::remove_helper(&git::Git::at(&vault));
    ctx.store.forget()?;
    if ctx.json {
        println!(
            "{}",
            serde_json::to_string(&current_status(ctx)).unwrap_or_default()
        );
    } else {
        println!(
            "This machine no longer syncs the second brain. Your notes stay in {}.",
            vault.display()
        );
    }
    Ok(())
}

// -------------------------------------------------------------------------------------------- open

fn open(ctx: &Ctx) -> Result<(), Failure> {
    let vault = require_vault(&ctx.store.config())?;
    let opened = obsidian::open(&obsidian_env(ctx), &vault);
    let word = match &opened {
        Opened::Vault => "vault",
        Opened::AppOnly => "app",
        Opened::Download => "download",
        Opened::Failed(reason) => return Err(fail("other", reason.clone())),
    };
    if ctx.json {
        ok_json(json!({"opened": word}));
        return Ok(());
    }
    match opened {
        Opened::Vault => println!("Opened {} in Obsidian.", vault.display()),
        Opened::AppOnly => println!(
            "Obsidian does not know this vault yet. In Obsidian choose Open folder as vault and pick:\n  {}",
            vault.display()
        ),
        Opened::Download => println!(
            "Obsidian is not installed. Opened {}.",
            obsidian::DOWNLOAD_URL
        ),
        Opened::Failed(_) => {}
    }
    Ok(())
}

// ------------------------------------------------------------------------------ schedule, pause

fn set_schedule(ctx: &Ctx, on: bool) -> Result<(), Failure> {
    let supported = apply_schedule(ctx, on)?;
    if ctx.json {
        ok_json(json!({"schedule": if on { "on" } else { "off" }}));
    } else if on && !supported {
        println!("{}", schedule::linux_instructions(&exe()?));
    } else if on {
        println!(
            "Background sync on: every {} minutes.",
            schedule::JOB.interval_s / 60
        );
    } else {
        println!("Background sync off. '{PROG} brain sync' still syncs on demand.");
    }
    Ok(())
}

/// Installs or removes the background job and records the choice, printing nothing (`init` runs
/// it too, and its `--json` answer is one document). Returns whether this OS has a job to install.
fn apply_schedule(ctx: &Ctx, on: bool) -> Result<bool, Failure> {
    let mut config = ctx.store.config();
    let home = &ctx.path_env.home;
    let supported = matches!(ctx.path_env.os, HostOs::MacOs | HostOs::Windows);
    if on && config.path.is_none() {
        return Err(fail("not-configured", "set the second brain up first"));
    }
    if supported {
        if on {
            let exe = std::env::current_exe().map_err(|e| fail("io", e.to_string()))?;
            agent::install(home, &schedule::JOB, &exe, &ctx.store.log_path())?;
        } else {
            agent::uninstall(home, &schedule::JOB)?;
        }
    }
    config.schedule = on;
    ctx.store.save_config(&config)?;
    Ok(supported)
}

fn set_paused(ctx: &Ctx, paused: bool) -> Result<(), Failure> {
    let mut config = ctx.store.config();
    require_vault(&config)?;
    config.paused = paused;
    ctx.store.save_config(&config)?;
    if ctx.json {
        ok_json(json!({"paused": paused}));
    } else if paused {
        println!("Sync paused. Nothing is removed; '{PROG} brain resume' starts it again.");
    } else {
        println!("Sync resumed.");
    }
    Ok(())
}

// -------------------------------------------------------------------------------------------- auth

fn sources(ctx: &Ctx) -> Sources<'_> {
    Sources {
        wecoap: Box::new(|| wecoap_token(ctx).ok()),
        gh: Box::new(auth::gh_token),
        token: Box::new(|| token_store(ctx).get()),
    }
}

fn wecoap_token(ctx: &Ctx) -> Result<String, String> {
    let backend = Backend::from_env();
    let session = SessionStore::for_store(&ctx.root)
        .current(&backend, jiff::Timestamp::now().as_second())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "this machine is not signed in to HaryX".to_owned())?;
    auth::broker_token(backend.issuer(), &session.access_token).map_err(|e| e.to_string())
}

fn auth_verb(ctx: &Ctx, token_stdin: bool, wecoap: bool, clear: bool) -> Result<(), Failure> {
    if clear {
        token_store(ctx).clear();
        if ctx.json {
            ok_json(json!({}));
        } else {
            println!(
                "Forgot the token on this machine. Revoke it on GitHub if it should stop working everywhere:\n  https://github.com/settings/personal-access-tokens"
            );
        }
        return Ok(());
    }
    if token_stdin {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| fail("io", e.to_string()))?;
        let token = auth::validate_token(&text).map_err(|m| fail("refused", m))?;
        token_store(ctx).set(&token)?;
        if ctx.json {
            ok_json(json!({"auth": "token"}));
        } else {
            println!(
                "Token kept. It reaches your other machines with '{PROG} sync', end-to-end encrypted."
            );
            println!(
                "{}",
                dimmed(
                    "Use a fine-grained token with Contents read/write on the vault repository only. A lost machine means revoking it on GitHub."
                )
            );
        }
        return Ok(());
    }
    if wecoap {
        return link_wecoap(ctx);
    }
    let found = sources(ctx).first();
    let way = found.as_ref().map_or("none", |(w, _)| w.as_str());
    if ctx.json {
        ok_json(json!({"auth": way}));
        return Ok(());
    }
    match way {
        "wecoap" => println!("git signs in with the GitHub account linked to your WeCoAp sign-in."),
        "gh" => println!("git signs in with the gh CLI's GitHub login."),
        "token" => println!("git signs in with the token kept by HaryX."),
        _ => println!(
            "No way in to GitHub yet. Any one of:\n  gh auth login\n  echo \"$TOKEN\" | {PROG} brain auth --token -\n  {PROG} brain auth --wecoap"
        ),
    }
    Ok(())
}

fn link_wecoap(ctx: &Ctx) -> Result<(), Failure> {
    let backend = Backend::from_env();
    let store = SessionStore::for_store(&ctx.root);
    let json = ctx.json;
    let show = |url: &str| {
        let opened = browser::open(url);
        if json {
            println!(
                "{}",
                json!({"event": "browser", "url": url, "opened": opened})
            );
        } else {
            println!("Opening your browser to link GitHub to your WeCoAp sign-in…");
            println!(
                "{}",
                dimmed(&format!("If it did not open, visit:\n  {url}"))
            );
        }
    };
    account::link_identity(&backend, &store, auth::IDP_ALIAS, LINK_TIMEOUT, show)
        .map_err(|e| fail("auth", e.to_string()))?;
    // Keycloak signs in even when it skipped the link: check that it is there.
    wecoap_token(ctx).map_err(|e| fail("auth", e))?;
    if json {
        ok_json(json!({"auth": "wecoap"}));
    } else {
        println!("GitHub linked. git now signs in through your WeCoAp account on every machine.");
    }
    Ok(())
}

fn git_credential(ctx: &Ctx, operation: &str) {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    if operation != "get" {
        return;
    }
    let request = auth::parse_request(&input);
    if let Some((way, reply)) = auth::answer_get(&request, &sources(ctx)) {
        print!("{reply}");
        let _ = ctx
            .store
            .update_state(|s| s.auth = Some(way.as_str().to_owned()));
    }
}

// ------------------------------------------------------------------------------------------ agents

/// Links (or unlinks) the second-brain skill and records which agents took it, printing nothing:
/// `init` runs it too, and its `--json` answer is one document.
fn apply_agents(ctx: &Ctx, on: bool) -> Result<agents::LinkReport, Failure> {
    let env = AgentEnv::from_process()?;
    let real = agents::write_skill(&ctx.store)?;
    let report = if on {
        agents::link(&env, &real)
    } else {
        agents::unlink(&env, &real);
        agents::LinkReport::default()
    };
    ctx.store.update_state(|s| {
        s.agents_linked = report.linked.clone();
        s.agents_skipped = report.skipped.clone();
    })?;
    Ok(report)
}

fn set_agents(ctx: &Ctx, on: bool) -> Result<(), Failure> {
    let agents::LinkReport { linked, skipped } = apply_agents(ctx, on)?;
    if ctx.json {
        ok_json(json!({"agentsLinked": linked, "agentsSkipped": skipped}));
        return Ok(());
    }
    if !on {
        println!("The second-brain skill is removed from your AI agents.");
        return Ok(());
    }
    if linked.is_empty() {
        println!("No installed AI agent took the second-brain skill.");
    } else {
        println!("Linked the second-brain skill into: {}", linked.join(", "));
    }
    for s in &skipped {
        println!(
            "  {}",
            dimmed(&format!("skipped {}: {}", s.agent, s.reason))
        );
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------ doctor

fn doctor(ctx: &Ctx) -> Result<(), Failure> {
    let config = ctx.store.config();
    let mut checks: Vec<(&str, bool, String)> = Vec::new();
    let git_ok = git::installed();
    checks.push((
        "git",
        git_ok,
        if git_ok {
            "installed".into()
        } else {
            install_hint("git")
        },
    ));
    let lfs_ok = git::lfs_installed();
    checks.push((
        "git-lfs",
        lfs_ok,
        if lfs_ok {
            "installed".into()
        } else {
            install_hint("git-lfs")
        },
    ));
    let way = sources(ctx).first().map(|(w, _)| w.as_str());
    checks.push((
        "sign-in",
        way.is_some(),
        way.map_or_else(
            || fix_hint("auth").unwrap_or_default(),
            |w| format!("through {w}"),
        ),
    ));
    if let Some(vault) = config.path.as_deref().filter(|p| p.join(".git").is_dir()) {
        let g = git::Git::at(vault);
        let reach = g.ok(&["ls-remote", "--exit-code", "origin", "HEAD"]);
        checks.push((
            "remote",
            reach.is_ok(),
            match &reach {
                Ok(_) => "reachable".into(),
                Err(e) => brain_sync::classify(e).message,
            },
        ));
        let plugin = vault.join(".obsidian/plugins/obsidian-git").is_dir();
        checks.push((
            "obsidian-git",
            !plugin,
            if plugin {
                "the Obsidian Git plugin is installed in this vault: turn it off, HaryX syncs (two programs committing to one folder race each other)".into()
            } else {
                "not installed (good: HaryX syncs)".into()
            },
        ));
    }
    let obsidian = obsidian::state(&obsidian_env(ctx), config.path.as_deref());
    checks.push((
        "obsidian",
        obsidian != ObsidianState::NotInstalled,
        match obsidian {
            ObsidianState::Registered => "knows the vault".into(),
            ObsidianState::NotRegistered => "installed".into(),
            ObsidianState::NotInstalled => format!("not installed: {}", obsidian::DOWNLOAD_URL),
        },
    ));
    let all_ok = checks.iter().all(|(_, ok, _)| *ok);
    if ctx.json {
        let list: Vec<Value> = checks
            .iter()
            .map(|(name, ok, detail)| json!({"check": name, "ok": ok, "detail": detail}))
            .collect();
        println!("{}", json!({"ok": all_ok, "checks": list}));
        return Ok(());
    }
    for (name, ok, detail) in &checks {
        let mark = if *ok { accent("ok") } else { warn_text("!!") };
        println!("  {mark}  {name:<13} {detail}");
    }
    Ok(())
}
