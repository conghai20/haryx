//! Codex's shared background server (`codex app-server` started with `--managed-daemon`, Codex 0.174+).
//! Terminal `codex` sessions read their sign-in from it, and it reads `auth.json` only when it starts,
//! so after a switch new sessions keep the previous account until it restarts. HaryX restarts it once
//! no session would be cut off ([`settle`]), and runs its own sessions with `--no-daemon`
//! ([`supports_no_daemon`]) so they always start on the live account.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use super::CodexStore;
use super::running::codex_name;
use crate::spawn::{self, RunOptions};

const RESTART_TIMEOUT: Duration = Duration::from_secs(30);
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const PS_TIMEOUT: Duration = Duration::from_secs(5);

/// What happened to the background server after a switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settle {
    /// None runs, or it started after the last switch: new sessions get the live account.
    Current,
    /// It held an older account and was restarted.
    Restarted,
    /// It holds an older account, but restarting it would stop these Codex sessions.
    Waiting(Vec<String>),
    /// It holds an older account and the restart failed.
    Failed(String),
}

impl Settle {
    /// The JSON name (`restarted`, `waiting`, `failed`), `None` when nothing needed doing.
    pub fn name(&self) -> Option<&'static str> {
        match self {
            Settle::Current => None,
            Settle::Restarted => Some("restarted"),
            Settle::Waiting(_) => Some("waiting"),
            Settle::Failed(_) => Some("failed"),
        }
    }

    /// The sessions a restart would stop (`Waiting` only).
    pub fn sessions(&self) -> &[String] {
        match self {
            Settle::Waiting(names) => names,
            _ => &[],
        }
    }
}

#[derive(Deserialize)]
struct PidFile {
    pid: i64,
    #[serde(rename = "processIdentity")]
    identity: Option<Identity>,
}

#[derive(Deserialize)]
struct Identity {
    #[serde(rename = "startSeconds")]
    start_seconds: i64,
}

fn daemon_dir(home: &Path) -> PathBuf {
    home.join("app-server-daemon")
}

fn read_pid(path: &Path) -> Option<PidFile> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// When the running background server started (unix seconds), `None` when none runs. A server
/// whose pid file has no start time counts as started at 0, so any switch makes it stale.
pub fn started_at(home: &Path) -> Option<i64> {
    let file = read_pid(&daemon_dir(home).join("daemon.pid"))?;
    crate::process::is_pid_alive(file.pid).then(|| file.identity.map_or(0, |i| i.start_seconds))
}

/// When the last switch happened, `None` before the first.
fn last_switch(store: &CodexStore) -> Option<i64> {
    store.switches().last().map(|&(at, _)| at)
}

/// The decision, apart from reading the machine: restart only a stale server, and only when no
/// session depends on it.
pub fn settle_with(
    started_at: Option<i64>,
    switched_at: Option<i64>,
    sessions: impl FnOnce() -> Vec<String>,
    restart: impl FnOnce() -> Result<(), String>,
) -> Settle {
    let (Some(started), Some(switched)) = (started_at, switched_at) else {
        return Settle::Current;
    };
    if started >= switched {
        return Settle::Current;
    }
    let sessions = sessions();
    if !sessions.is_empty() {
        return Settle::Waiting(sessions);
    }
    match restart() {
        Ok(()) => Settle::Restarted,
        Err(e) => Settle::Failed(e),
    }
}

/// Brings the background server up to the live account when that stops nothing.
pub fn settle(store: &CodexStore) -> Settle {
    let home = store.codex_home();
    settle_with(
        started_at(home),
        last_switch(store),
        || running(home).on_server,
        || restart(store),
    )
}

/// What to tell the user about the background server after switching away from `old`; `None` when
/// nothing needed doing.
pub fn message(settled: &Settle, old: &str) -> Option<String> {
    const CMD: &str = "haryx ai --provider codex";
    match settled {
        Settle::Current => None,
        Settle::Restarted => Some(
            "Restarted Codex's background server, so new codex sessions use the new account."
                .into(),
        ),
        Settle::Waiting(names) => Some(format!(
            "{} running: they and new codex sessions stay on {old} until Codex's background server \
             restarts. HaryX restarts it once they end; to do it now (it stops them): {CMD} restart-server",
            names.join(", ")
        )),
        Settle::Failed(why) => Some(format!(
            "Could not restart Codex's background server ({why}); new codex sessions may stay on \
             {old}. Run: codex app-server daemon restart"
        )),
    }
}

/// Restarts the background server, `Ok(false)` when none runs.
pub fn restart_now(store: &CodexStore) -> Result<bool, String> {
    if started_at(store.codex_home()).is_none() {
        return Ok(false);
    }
    restart(store).map(|()| true)
}

fn restart(store: &CodexStore) -> Result<(), String> {
    let bin = store.codex_bin().map_err(|e| e.to_string())?;
    let opts = RunOptions {
        env: vec![("CODEX_HOME".into(), store.codex_home().into())],
        timeout: Some(RESTART_TIMEOUT),
        ..Default::default()
    };
    let argv = [
        bin.as_os_str(),
        "app-server".as_ref(),
        "daemon".as_ref(),
        "restart".as_ref(),
    ];
    let out = spawn::run(&argv, &opts).map_err(|e| e.to_string())?;
    if out.success() {
        return Ok(());
    }
    let why = out.stderr.trim();
    Err(if why.is_empty() {
        format!("codex exited with {:?}", out.code)
    } else {
        why.to_owned()
    })
}

/// Whether this `codex` has `--no-daemon` (0.174+); older ones have no background server to avoid.
pub fn supports_no_daemon(bin: &Path) -> bool {
    let opts = RunOptions {
        timeout: Some(PROBE_TIMEOUT),
        ..Default::default()
    };
    let argv = [bin.as_os_str(), "--help".as_ref()];
    spawn::run(&argv, &opts).is_ok_and(|out| out.stdout.contains("--no-daemon"))
}

/// The Codex processes running now, by what they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Running {
    /// Codex sessions that keep the account they started with: the CLI, the Codex app, an editor's
    /// `codex app-server`. Never the background server or its updater.
    pub holding: Vec<String>,
    /// Those of them a restart of the background server would stop: the CLI and the app, not an
    /// editor's own server or a `--no-daemon` session.
    pub on_server: Vec<String>,
}

/// What one process is, by its command line: `None` for anything but Codex and for the background
/// server and its updater; else its name and whether it runs on the background server.
pub fn classify(args: &str) -> Option<(String, bool)> {
    let mut words = args.split_whitespace();
    let name = codex_name(words.next()?)?;
    let rest: Vec<&str> = words.collect();
    let has = |flag: &str| rest.contains(&flag);
    if has("--managed-daemon") || has("pid-update-loop") {
        return None;
    }
    let independent = has("app-server") || has("--no-daemon");
    Some((name, !independent))
}

#[cfg(any(unix, test))]
impl Running {
    fn from_args<'a>(lines: impl IntoIterator<Item = &'a str>) -> Running {
        let mut running = Running::default();
        for (name, on_server) in lines.into_iter().filter_map(classify) {
            if on_server {
                running.on_server.push(name.clone());
            }
            running.holding.push(name);
        }
        running
    }
}

/// The Codex processes running now.
#[cfg(unix)]
pub fn running(_home: &Path) -> Running {
    let opts = RunOptions {
        timeout: Some(PS_TIMEOUT),
        ..Default::default()
    };
    match spawn::run(&["ps", "-A", "-o", "args="], &opts) {
        Ok(out) => Running::from_args(out.stdout.lines()),
        Err(e) => {
            // Not knowing must never read as "nothing would stop".
            log::debug!("ps failed: {e}");
            let unknown = vec!["codex (could not list processes)".to_owned()];
            Running {
                holding: unknown.clone(),
                on_server: unknown,
            }
        }
    }
}

/// Windows shows no command lines here, so every `codex.exe` but the server and its updater (by
/// their pid files) counts as on the server: an editor's `codex app-server` and `--no-daemon`
/// sessions hold a restart back too.
#[cfg(windows)]
pub fn running(home: &Path) -> Running {
    let _ = PS_TIMEOUT;
    let dir = daemon_dir(home);
    let helpers: Vec<i64> = ["daemon.pid", "daemon-updater.pid"]
        .iter()
        .filter_map(|f| read_pid(&dir.join(f)).map(|p| p.pid))
        .collect();
    let names: Vec<String> = super::running::processes()
        .into_iter()
        .filter(|(pid, _)| !helpers.contains(&i64::from(*pid)))
        .filter_map(|(_, exe)| codex_name(&exe))
        .collect();
    Running {
        holding: names.clone(),
        on_server: names,
    }
}

#[cfg(not(any(unix, windows)))]
pub fn running(_home: &Path) -> Running {
    Running::default()
}

#[cfg(test)]
mod tests;
