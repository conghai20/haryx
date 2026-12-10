//! The Claude Code statusline bridge: live usage for the account a session runs on, at no request.
//!
//! Claude Code reads the rate-limit headers of every response it gets and hands them to its
//! statusline command on stdin (`rate_limits.five_hour` / `seven_day`: `used_percentage` 0-100,
//! `resets_at` epoch seconds). With `haryx ai statusline install`, that command is
//! `haryx ai statusline run`: it stores the reading for the session's account, then prints the
//! statusline the user had before (run with the same input), or that account and its use.
//!
//! The account is the login of the session's config home (`CLAUDE_CONFIG_DIR`, else `~/.claude`),
//! read from its `.claude.json`, so a `haryx ai run` profile session counts for its own account.
//!
//! An idle session keeps handing over its last reading, and two sessions of one account hand over
//! different ones, so a reading is stored only when it moves usage forward: within one window
//! usage never falls, so a lower figure for the same window is an older reading and is dropped,
//! and a reading equal to the stored one says nothing new. While readings keep arriving the
//! collector does not poll the account (a [`HOLD_S`] hold); once they stop, polling resumes.
//!
//! Near a switch line the hold is [`NEAR_LINE_HOLD_S`] and the account is due when it ends: a
//! request refused at the limit hands the statusline no new reading, so readings stop exactly when
//! the account runs out, and only the endpoint can then say so.

mod install;
mod owner;

pub use owner::{Owner, SWITCH_SETTLE_S, answered_since, owner};

pub use install::{Installed, install, previous_command, status, uninstall};

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::error::Result;
use crate::oauth::{build_usage_result, iso_utc, parse_iso_epoch, py_num};
use crate::paths;
use crate::switcher::Switcher;
use crate::usage_store::{Identity, LiveHold};

/// `lastGood["source"]` of a reading taken from Claude Code's statusline input.
pub const SOURCE: &str = "statusline";

/// How long after a live reading the collector leaves the account alone. The active account's
/// slowest poll cadence ([`crate::poll_policy::ACTIVE_MAX_INTERVAL_S`]), so a session that stops
/// sending readings costs no more than one skipped poll.
pub const HOLD_S: f64 = crate::poll_policy::ACTIVE_MAX_INTERVAL_S;

/// The hold near a switch line ([`crate::poll_policy::near_a_line`]): the engine's urgent cadence,
/// so an account that ran out is switched away from as soon as without Live usage.
pub const NEAR_LINE_HOLD_S: f64 = crate::poll_policy::URGENT_INTERVAL_S;

/// Resets this close together are the same window (the endpoint and the headers round the
/// reset differently).
const SAME_WINDOW_S: f64 = 120.0;

/// The longest the previous statusline command may run before it is stopped.
const PREVIOUS_TIMEOUT: Duration = Duration::from_secs(5);

const WINDOWS: [&str; 2] = ["five_hour", "seven_day"];

/// The usage reading in a statusline input, normalised like an endpoint reading (`pct`,
/// `resets_at`, `countdown`, `clock`) with `source` [`SOURCE`]. `None` when the input has no
/// usable `rate_limits` (API-key sessions, before the first response).
pub fn reading(input: &Value) -> Option<Map<String, Value>> {
    let limits = input.get("rate_limits")?.as_object()?;
    let mut body = Map::new();
    for key in WINDOWS {
        let Some(window) = limits.get(key).and_then(Value::as_object) else {
            continue;
        };
        let Some(pct) = window
            .get("used_percentage")
            .and_then(py_num)
            .filter(|p| p.is_finite() && *p >= 0.0)
        else {
            continue;
        };
        let resets_at = window.get("resets_at").and_then(reset_iso);
        body.insert(
            key.into(),
            json!({"utilization": pct, "resets_at": resets_at}),
        );
    }
    if body.is_empty() {
        return None;
    }
    let mut usage = build_usage_result(&Value::Object(body)).ok()??;
    usage.insert("source".into(), json!(SOURCE));
    Some(usage)
}

/// Epoch seconds (what Claude Code sends) or an ISO string, as the store's ISO form.
fn reset_iso(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => n.as_f64().filter(|f| *f > 0.0).and_then(iso_utc),
        _ => None,
    }
}

/// `(pct, reset epoch)` of window `key` in a stored or fresh reading.
fn window(usage: Option<&Value>, key: &str) -> Option<(f64, Option<f64>)> {
    let w = usage?.get(key)?.as_object()?;
    let pct = w.get("pct").and_then(py_num)?;
    let reset = w
        .get("resets_at")
        .and_then(Value::as_str)
        .and_then(parse_iso_epoch);
    Some((pct, reset))
}

/// Whether `fresh` is an older measurement than `stored` for one window: an earlier window, or
/// the same window at a lower figure.
fn behind(fresh: (f64, Option<f64>), stored: (f64, Option<f64>)) -> bool {
    match (fresh.1, stored.1) {
        (Some(f), Some(s)) if f < s - SAME_WINDOW_S => true,
        (Some(f), Some(s)) if f > s + SAME_WINDOW_S => false,
        _ => fresh.0 < stored.0,
    }
}

/// Whether `fresh` reads the same as `stored` for one window.
fn same(fresh: (f64, Option<f64>), stored: (f64, Option<f64>)) -> bool {
    let reset_same = match (fresh.1, stored.1) {
        (Some(f), Some(s)) => (f - s).abs() <= SAME_WINDOW_S,
        (None, None) => true,
        _ => false,
    };
    reset_same && (fresh.0 - stored.0).abs() < f64::EPSILON
}

/// The reading to store over `stored`, or `None` when `fresh` is older or says nothing new.
///
/// Windows the statusline does not carry (per-model `scoped`, `spend`) are kept from the stored
/// reading; a refused-probe mark is dropped, since the session's own requests are going through.
pub fn advance(stored: Option<&Value>, fresh: &Map<String, Value>) -> Option<Value> {
    let fresh_value = Value::Object(fresh.clone());
    let mut moved = false;
    for key in WINDOWS {
        let Some(new) = window(Some(&fresh_value), key) else {
            continue;
        };
        match window(stored, key) {
            Some(old) if behind(new, old) => return None,
            Some(old) if same(new, old) => {}
            _ => moved = true,
        }
    }
    if !moved {
        return None;
    }
    let mut merged = stored
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    merged.remove("rejected");
    for (key, value) in fresh {
        merged.insert(key.clone(), value.clone());
    }
    Some(Value::Object(merged))
}

/// How a stored reading holds its account off the collectors: [`HOLD_S`], then the account's plan;
/// near a switch line [`NEAR_LINE_HOLD_S`], then due (module docs).
pub fn hold_for(usage: &Value, threshold: f64, weekly: Option<f64>, models: &[String]) -> LiveHold {
    if crate::poll_policy::near_a_line(Some(usage), models, threshold, weekly) {
        LiveHold::ThenDue(NEAR_LINE_HOLD_S)
    } else {
        LiveHold::ThenPlan(HOLD_S)
    }
}

/// `(email, organizationUuid)` of the login in the session's config home.
fn session_identity(switcher: &Switcher) -> Option<(String, String)> {
    let path = paths::global_config_path_in(switcher.path_env());
    let text = std::fs::read_to_string(path).ok()?;
    let config: Value = serde_json::from_str(&text).ok()?;
    let oauth = config.get("oauthAccount")?.as_object()?;
    let email = oauth
        .get("emailAddress")?
        .as_str()
        .filter(|e| !e.is_empty())?;
    let org = oauth
        .get("organizationUuid")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some((email.to_owned(), org.to_owned()))
}

/// What one bridge call stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Fed {
    /// The session's account slot, when it has one.
    pub slot: Option<String>,
    /// The session's account as the statusline names it: its alias, else its email.
    pub account: Option<String>,
    /// Whether the reading moved the stored one forward.
    pub stored: bool,
}

/// The session's account: `(slot, identity, name)`, the name being its alias, else its email.
type SessionAccount = (String, Identity, String);

fn session_account(switcher: &Switcher) -> Result<Option<SessionAccount>> {
    let Some(identity) = session_identity(switcher) else {
        return Ok(None);
    };
    let Some(roster) = switcher.get_sequence_data()? else {
        return Ok(None);
    };
    let Some(slot) = Switcher::find_account_slot(&roster, &identity.0, &identity.1) else {
        return Ok(None);
    };
    let name = roster
        .get("accounts")
        .and_then(|a| a.get(&slot))
        .and_then(|r| r.get("alias"))
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty())
        .map_or_else(|| identity.0.clone(), str::to_owned);
    Ok(Some((slot, identity, name)))
}

/// When the active account last changed (`sequence.json`'s `switchedAt`), as epoch seconds.
fn switched_at(switcher: &Switcher) -> Option<f64> {
    let roster = switcher.get_sequence_data().ok()??;
    roster
        .get(crate::switcher::SWITCHED_AT)
        .and_then(Value::as_str)
        .and_then(parse_iso_epoch)
}

/// The session's transcript file named in a statusline input.
fn transcript(input: &Value) -> Option<&Path> {
    input
        .get("transcript_path")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(Path::new)
}

/// Store the usage in one statusline input for the session's account, and name that account.
/// Never fails the caller's statusline: an unknown login or a missing roster just stores nothing.
/// A reading that is not the account's own ([`owner`]) is not stored; the line still shows it.
pub fn feed(switcher: &Switcher, input: &Value) -> Result<Fed> {
    let Some((slot, identity, name)) = session_account(switcher)? else {
        return Ok(Fed {
            slot: None,
            account: None,
            stored: false,
        });
    };
    let stored = match reading(input) {
        Some(fresh) => {
            let (threshold, weekly, models) = switcher.poll_policy_inputs();
            switcher
                .usage_store
                .advance_live(&slot, &identity, |old, now| {
                    let trusted = match owner(old, &fresh, now) {
                        Owner::Same => true,
                        Owner::Other => false,
                        Owner::Unknown => answered_since(switched_at(switcher), transcript(input)),
                    };
                    let usage = trusted.then(|| advance(old, &fresh)).flatten()?;
                    let hold = hold_for(&usage, threshold, weekly, &models);
                    Some((usage, hold))
                })?
        }
        None => false,
    };
    Ok(Fed {
        slot: Some(slot),
        account: Some(name),
        stored,
    })
}

/// The line printed when there is no previous statusline: the session's account, then its use,
/// `work · 5h 98% · 7d 79%`. Either part is left out when unknown.
pub fn default_line(input: &Value, account: Option<&str>) -> String {
    let usage = reading(input).map(Value::Object);
    let windows = [("5h", "five_hour"), ("7d", "seven_day")]
        .iter()
        .filter_map(|(label, key)| {
            window(usage.as_ref(), key).map(|(p, _)| format!("{label} {p:.0}%"))
        });
    account
        .filter(|a| !a.is_empty())
        .map(str::to_owned)
        .into_iter()
        .chain(windows)
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Run the statusline command the user had before, with the same input; its output, or `None`
/// when it failed to start or ran past [`PREVIOUS_TIMEOUT`].
pub fn run_previous(command: &str, input: &str, cwd: Option<&Path>) -> Option<String> {
    let mut cmd = shell(command);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(dir) = cwd.filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < PREVIOUS_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(15));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The shell Claude Code runs statusline commands in: `sh` on macOS and Linux; on Windows `bash`
/// (Git Bash, which Claude Code needs) when on the PATH, else `cmd`.
fn shell(command: &str) -> Command {
    if cfg!(windows) {
        if which_bash() {
            let mut c = Command::new("bash");
            c.args(["-c", command]);
            return c;
        }
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        return c;
    }
    let mut c = Command::new("sh");
    c.args(["-c", command]);
    c
}

fn which_bash() -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("bash.exe").is_file()))
}

#[cfg(test)]
mod tests;
