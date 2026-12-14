//! Codex's 5-hour and weekly limits, per account.
//!
//! - The **active** account: the newest `token_count.rate_limits` in rollouts written since it
//!   became active (`source: "log"`), else the usage API.
//! - **Inactive** accounts: `GET <chatgpt>/wham/usage` with the slot's access token
//!   (`backend-client/src/client.rs`), at most once per [`poll_policy::MIN_INTERVAL_S`] per slot,
//!   longer after an error (`source: "api"`).
//!
//! Readings are kept in `usage.json` (no tokens). Parsing is lenient: a shape HaryX doesn't know
//! hides the bars and is logged once; it never fails `list`.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::Kind;
use super::refresh::{self, Endpoints, RefreshError};
use super::rollout::{self, Line};
use super::store::{Account, CodexStore};
use crate::json_output::timestamp;
use crate::oauth::{FetchError, http};
use crate::{fsutil, pace, poll_policy};

const TIMEOUT: Duration = Duration::from_secs(15);
const FILE: &str = "usage.json";
/// Wait after a failed usage call before the next one for that slot.
const ERROR_BACKOFF_S: f64 = poll_policy::EDGE_BACKOFF_S;
const FIVE_HOUR_S: i64 = 5 * 3600;
const WEEK_S: i64 = 7 * 86_400;

/// One limit window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// Percent used, 0 to 100.
    pub used_pct: f64,
    pub window_s: Option<i64>,
    /// Unix seconds.
    pub resets_at: Option<i64>,
}

/// Where a reading came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Api,
    Log,
}

/// What an account's limits looked like at `read_at`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub plan: Option<String>,
    pub source: Source,
    pub read_at: i64,
}

impl Reading {
    /// The fuller of the two windows, for ranking and auto-switch.
    pub fn binding_pct(&self) -> Option<f64> {
        [&self.five_hour, &self.seven_day]
            .into_iter()
            .flatten()
            .map(|w| w.used_pct)
            .reduce(f64::max)
    }
}

/// `usage.json`: per slot, the last reading and when the API may be asked again.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    #[serde(default)]
    slots: BTreeMap<i64, Entry>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Entry {
    #[serde(default)]
    reading: Option<Reading>,
    #[serde(default)]
    next_poll_at: f64,
}

/// Sort two windows into 5-hour and weekly by their length, falling back to Codex's order
/// (primary is the short one).
fn place(windows: [Option<Window>; 2]) -> (Option<Window>, Option<Window>) {
    let [primary, secondary] = windows;
    let is_week = |w: &Window| w.window_s.is_some_and(|s| s >= 2 * 86_400);
    let is_short = |w: &Window| w.window_s.is_some_and(|s| s <= 12 * 3600);
    match (&primary, &secondary) {
        (Some(p), _) if is_week(p) && secondary.as_ref().is_none_or(is_short) => {
            (secondary, primary)
        }
        _ => (primary, secondary),
    }
}

fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn int(v: Option<&Value>) -> Option<i64> {
    number(v).map(|n| n as i64)
}

/// A `wham/usage` window: `{used_percent, limit_window_seconds, reset_after_seconds, reset_at}`.
fn api_window(v: &Value, now: i64) -> Option<Window> {
    let used_pct = number(v.get("used_percent"))?;
    let resets_at = int(v.get("reset_at"))
        .or_else(|| int(v.get("reset_after_seconds")).map(|after| now + after));
    Some(Window {
        used_pct: used_pct.clamp(0.0, 100.0),
        window_s: int(v.get("limit_window_seconds")),
        resets_at,
    })
}

/// A rollout window: `{used_percent, window_minutes, resets_at}`.
fn log_window(v: &Value) -> Option<Window> {
    let used_pct = number(v.get("used_percent"))?;
    Some(Window {
        used_pct: used_pct.clamp(0.0, 100.0),
        window_s: int(v.get("window_minutes")).map(|m| m * 60),
        resets_at: int(v.get("resets_at")),
    })
}

/// A `wham/usage` answer, or `None` for a shape HaryX doesn't know.
pub fn parse_api(body: &Value, now: i64) -> Option<Reading> {
    let limits = body.get("rate_limit").filter(|v| v.is_object())?;
    let window = |k: &str| limits.get(k).and_then(|w| api_window(w, now));
    let (five_hour, seven_day) = place([window("primary_window"), window("secondary_window")]);
    let limited = limits.get("limit_reached").and_then(Value::as_bool) == Some(true);
    if five_hour.is_none() && seven_day.is_none() && !limited {
        return None;
    }
    let (five_hour, seven_day) = if five_hour.is_none() && seven_day.is_none() {
        // Limit reached with no window detail: show a full 5-hour bar rather than nothing.
        let full = Window {
            used_pct: 100.0,
            window_s: Some(FIVE_HOUR_S),
            resets_at: None,
        };
        (Some(full), None)
    } else {
        (five_hour, seven_day)
    };
    Some(Reading {
        five_hour,
        seven_day,
        plan: body
            .get("plan_type")
            .and_then(Value::as_str)
            .map(str::to_owned),
        source: Source::Api,
        read_at: now,
    })
}

/// Codex's main rate-limit bucket. A rollout's `rate_limits` can also be a model's own bucket
/// (`limit_id` such as `codex_<model>`, `codex-api/src/rate_limits.rs`); Codex names the main one
/// `codex`, or leaves it unnamed (`core/src/state/session.rs`, `merge_rate_limit_fields`).
const MAIN_LIMIT_ID: &str = "codex";

/// Whether a rollout's `rate_limits` is the account's main bucket, not a model's own.
pub fn is_main_bucket(rate_limits: &Value) -> bool {
    match rate_limits.get("limit_id") {
        None | Some(Value::Null) => true,
        Some(id) => id.as_str() == Some(MAIN_LIMIT_ID),
    }
}

/// A rollout's `rate_limits`, or `None` for a shape HaryX doesn't know or a model's own bucket.
pub fn parse_log(rate_limits: &Value, read_at: i64) -> Option<Reading> {
    if !is_main_bucket(rate_limits) {
        return None;
    }
    let window = |k: &str| rate_limits.get(k).and_then(log_window);
    let (five_hour, seven_day) = place([window("primary"), window("secondary")]);
    if five_hour.is_none() && seven_day.is_none() {
        return None;
    }
    Some(Reading {
        five_hour,
        seven_day,
        plan: rate_limits
            .get("plan_type")
            .and_then(Value::as_str)
            .map(str::to_owned),
        source: Source::Log,
        read_at,
    })
}

/// The newest rate-limit reading for `account` in rollouts modified at or after `since`. A session
/// started before a switch keeps its account and keeps writing that account's limits, so a rollout
/// whose `session_meta` names another creator is skipped. One that names none (an older Codex)
/// counts, as before.
pub fn newest_log_reading(store: &CodexStore, account: &Account, since: i64) -> Option<Reading> {
    let mut files: Vec<(i64, std::path::PathBuf)> = rollout::files(store.codex_home())
        .into_iter()
        .filter_map(|p| Some((rollout::mtime(&p)?, p)))
        .filter(|(m, _)| *m >= since)
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (mtime, path) in files {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        if !written_by(&text, account) {
            continue;
        }
        let newest = text
            .lines()
            .rev()
            .find_map(|l| match rollout::parse_line(l)? {
                Line::TokenCount {
                    at,
                    rate_limits: Some(r),
                    ..
                } if at.unwrap_or(mtime) >= since => parse_log(&r, at.unwrap_or(mtime)),
                _ => None,
            });
        if newest.is_some() {
            return newest;
        }
    }
    None
}

/// Whether a rollout's session is `account`'s, or names no creator.
fn written_by(text: &str, account: &Account) -> bool {
    let creator = text.lines().find_map(|l| match rollout::parse_line(l)? {
        Line::Meta {
            account_id,
            user_id,
            ..
        } => Some((account_id, user_id)),
        _ => None,
    });
    match creator {
        Some((None, None)) | None => true,
        Some((account_id, user_id)) => super::history::created_by(account, &account_id, &user_id),
    }
}

/// Ask `wham/usage` for one sign-in's limits.
pub fn fetch(
    endpoints: &Endpoints,
    access_token: &str,
    account_id: Option<&str>,
    now: i64,
) -> Result<Option<Reading>, FetchError> {
    let url = format!("{}/wham/usage", endpoints.chatgpt);
    let bearer = format!("Bearer {access_token}");
    let mut headers = vec![
        ("Authorization", bearer.as_str()),
        ("Accept", "application/json"),
    ];
    if let Some(id) = account_id {
        headers.push(("chatgpt-account-id", id));
    }
    let body = http::get_no_redirect(&url, &headers, TIMEOUT)?.json()?;
    let reading = parse_api(&body, now);
    if reading.is_none() {
        log_unknown_shape(&body);
    }
    Ok(reading)
}

/// Logged once per process: the keys, never the values.
fn log_unknown_shape(body: &Value) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let keys: Vec<&str> = body
            .as_object()
            .map(|o| o.keys().map(String::as_str).collect())
            .unwrap_or_default();
        log::warn!("Codex usage answer has an unknown shape (keys: {keys:?}); limits hidden");
    });
}

/// Readings for every slot. `network` false reads only the cache and the logs.
pub fn read_all(
    store: &CodexStore,
    endpoints: &Endpoints,
    now: i64,
    network: bool,
) -> BTreeMap<i64, Reading> {
    let (accounts, active) = store.list().unwrap_or_default();
    let mut cache = load(store);
    let since = store.switches().last().map_or(0, |(at, _)| *at);
    let mut out = BTreeMap::new();
    for account in accounts.iter().filter(|a| a.credential == Kind::ChatGpt) {
        let entry = cache.slots.entry(account.num).or_default();
        let is_active = active == Some(account.num);
        if is_active && let Some(r) = newest_log_reading(store, account, since) {
            entry.reading = Some(r);
        } else if network && account.signed_in && now as f64 >= entry.next_poll_at {
            poll(store, account, endpoints, now, is_active, entry);
        }
        if let Some(r) = &entry.reading {
            out.insert(account.num, r.clone());
        }
    }
    cache
        .slots
        .retain(|num, _| accounts.iter().any(|a| a.num == *num));
    save(store, &cache);
    out
}

fn poll(
    store: &CodexStore,
    account: &Account,
    endpoints: &Endpoints,
    now: i64,
    is_active: bool,
    entry: &mut Entry,
) {
    let sign_in = if is_active {
        // Codex owns the active tokens: use what it last wrote, never refresh them.
        store
            .live()
            .and_then(|l| l.read())
            .ok()
            .flatten()
            .filter(|a| {
                a.identity()
                    .is_ok_and(|i| i.key() == account.identity_key())
            })
            .ok_or(())
    } else {
        refresh::fresh_sign_in(store, account, endpoints, now).map_err(|e| {
            if let RefreshError::Transient(m) = e {
                log::debug!("Codex account {}: {m}", account.num);
            }
        })
    };
    let Ok(auth) = sign_in else {
        entry.next_poll_at = now as f64 + ERROR_BACKOFF_S;
        return;
    };
    let Some(token) = auth.access_token() else {
        return;
    };
    match fetch(endpoints, token, auth.account_id().as_deref(), now) {
        Ok(reading) => {
            entry.reading = reading;
            entry.next_poll_at = now as f64 + poll_policy::MIN_INTERVAL_S;
        }
        Err(e) => {
            let wait = match e.status() {
                Some(429) => poll_policy::POST_429_MIN_INTERVAL_S,
                _ => ERROR_BACKOFF_S,
            };
            log::debug!("Codex usage for account {} failed: {e}", account.num);
            entry.next_poll_at = now as f64 + wait;
        }
    }
}

fn load(store: &CodexStore) -> Cache {
    std::fs::read_to_string(store.root().join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save(store: &CodexStore, cache: &Cache) {
    let path = store.root().join(FILE);
    let result = std::fs::create_dir_all(store.root()).and_then(|()| {
        let text = serde_json::to_string_pretty(cache).map_err(std::io::Error::other)?;
        fsutil::atomic_write_text(&path, &text, fsutil::WriteOptions::default())
    });
    if let Err(e) = result {
        log::warn!("could not save {}: {e}", path.display());
    }
}

/// A window in the contract's shape: `utilization`, `resetsAt`, `source`, `readAt`, and the
/// forecast from [`pace`].
pub fn window_json(w: &Window, source: Source, read_at: i64, five_hour: bool) -> Value {
    let resets_iso = w.resets_at.map(|t| timestamp(t as f64));
    let mut out = Map::new();
    out.insert("utilization".into(), json!(round1(w.used_pct)));
    out.insert("resetsAt".into(), resets_iso.clone().unwrap_or(Value::Null));
    out.insert("source".into(), json!(source));
    out.insert("readAt".into(), timestamp(read_at as f64));
    let mut params = if five_hour {
        pace::PaceParams::FIVE_HOUR
    } else {
        pace::PaceParams::default()
    };
    params.period_s = w
        .window_s
        .unwrap_or(if five_hour { FIVE_HOUR_S } else { WEEK_S }) as f64;
    let entry = json!({"pct": w.used_pct, "resets_at": resets_iso});
    let result = pace::compute_pace_with(Some(&entry), Some(read_at as f64), params);
    out.insert(
        "expectedPct".into(),
        result.map_or(Value::Null, |r| json!(round1(r.expected_pct))),
    );
    out.insert(
        "projectedExhaustionAt".into(),
        result
            .and_then(|r| pace::projected_exhaustion_ts(&r, read_at as f64))
            .map_or(Value::Null, timestamp),
    );
    out.insert(
        "willLastToReset".into(),
        result
            .and_then(|r| pace::will_last_to_reset(&r))
            .map_or(Value::Null, Value::Bool),
    );
    Value::Object(out)
}

/// `{"fiveHour", "sevenDay"}` for `list --json`.
pub fn usage_json(r: &Reading) -> Value {
    let w = |w: &Option<Window>, five| {
        w.as_ref()
            .map_or(Value::Null, |w| window_json(w, r.source, r.read_at, five))
    };
    json!({"fiveHour": w(&r.five_hour, true), "sevenDay": w(&r.seven_day, false)})
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests;
