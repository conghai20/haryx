//! Token usage from Codex's rollouts, as rows for the shared usage report.
//!
//! The index (`rollouts.json` in the store) keeps each rollout's summary keyed by path, with the
//! size and modification time it was read at, so a run reads only new or changed files, as
//! `usage_history/index.rs` does for Claude.
//!
//! Attribution: a ChatGPT session names its creator in `session_meta` (`creator_account_id`,
//! `creator_user_id`), matched against the slots' ids. A session with no creator (an API key, or a
//! Codex older than account scoping) goes to the account active when it started, from the switch
//! log, and is marked approximate. Sessions from before HaryX knew of Codex stay unattributed
//! ("unknown").

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::rollout::{self, Line, Usage};
use super::{CodexStore, Kind};
use crate::fsutil::{self, WriteOptions};
use crate::locking::FileLock;
use crate::usage_history::Tokens;
use crate::usage_history::report::{self, Query, Row};

const INDEX_FILE: &str = "rollouts.json";
/// 2 added `updated`, `model` and `limits` (`sessions`).
const INDEX_VERSION: u32 = 2;
const LOCK_TIMEOUT: Duration = Duration::from_secs(30);
const HOUR: i64 = 3600;

/// One hour of one model in one session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bucket {
    pub hour: i64,
    pub model: String,
    pub replies: u64,
    pub input: u64,
    pub cached_input: u64,
    pub output: u64,
    pub reasoning: u64,
}

/// What one rollout says, summarised.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub cwd: String,
    pub account_id: Option<String>,
    pub user_id: Option<String>,
    /// The first reply's time, else the file's time: what the switch log is matched against.
    pub started: i64,
    /// The newest reply's time, else the file's time.
    #[serde(default)]
    pub updated: i64,
    /// The last model the session used.
    #[serde(default)]
    pub model: Option<String>,
    /// The newest `rate_limits` reading in the session, as Codex wrote it.
    #[serde(default)]
    pub limits: Option<LimitsSeen>,
    pub buckets: Vec<Bucket>,
}

/// A `token_count.rate_limits` object and the time it was written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitsSeen {
    pub at: i64,
    pub rate_limits: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Entry {
    size: u64,
    mtime: i64,
    session: Session,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: BTreeMap<String, Entry>,
}

/// Summarise one rollout's text. `fallback_time` stands in for a file without timestamps.
pub fn summarise(text: &str, fallback_time: i64) -> Session {
    let mut session = Session {
        started: fallback_time,
        updated: fallback_time,
        ..Session::default()
    };
    let mut model = String::new();
    let mut last_total: Option<Usage> = None;
    let mut first_reply: Option<i64> = None;
    let mut buckets: BTreeMap<(i64, String), Bucket> = BTreeMap::new();
    for line in text.lines() {
        match rollout::parse_line(line) {
            Some(Line::Meta {
                id,
                cwd,
                account_id,
                user_id,
            }) => {
                // A resumed or forked rollout can repeat the meta; the first one names the session.
                if session.id.is_empty() {
                    session.id = id;
                    session.cwd = cwd.unwrap_or_default();
                    session.account_id = account_id;
                    session.user_id = user_id;
                }
            }
            Some(Line::Model(m)) => {
                session.model = Some(m.clone());
                model = m;
            }
            Some(Line::TokenCount {
                at,
                usage,
                total,
                rate_limits,
            }) => {
                if let Some(rate_limits) = rate_limits.filter(super::limits::is_main_bucket) {
                    session.limits = Some(LimitsSeen {
                        at: at.unwrap_or(fallback_time),
                        rate_limits,
                    });
                }
                let Some(reply) = reply_usage(usage, total, &mut last_total) else {
                    continue;
                };
                let at = at.unwrap_or(fallback_time);
                first_reply.get_or_insert(at);
                session.updated = session.updated.max(at);
                let hour = at - at.rem_euclid(HOUR);
                let b = buckets
                    .entry((hour, model.clone()))
                    .or_insert_with(|| Bucket {
                        hour,
                        model: model.clone(),
                        ..Bucket::default()
                    });
                b.replies += 1;
                b.input += reply.input;
                b.cached_input += reply.cached_input;
                b.output += reply.output;
                b.reasoning += reply.reasoning;
            }
            _ => {}
        }
    }
    if let Some(t) = first_reply {
        session.started = t;
    }
    session.buckets = buckets.into_values().collect();
    session
}

/// A reply's tokens, or `None` for a `token_count` that repeats the session's total.
fn reply_usage(
    last: Option<Usage>,
    total: Option<Usage>,
    prev_total: &mut Option<Usage>,
) -> Option<Usage> {
    match total {
        Some(total) => {
            if prev_total.as_ref() == Some(&total) {
                return None;
            }
            *prev_total = Some(total);
            last.filter(|u| !u.is_zero())
        }
        None => last.filter(|u| !u.is_zero()),
    }
}

/// Bring the index up to date with the rollouts under the live `CODEX_HOME`, and return every
/// session it knows.
pub fn sessions(store: &CodexStore) -> Vec<Session> {
    let index_path = store.root().join(INDEX_FILE);
    let _lock = std::fs::create_dir_all(store.root())
        .ok()
        .and_then(|_| FileLock::lock(store.root().join(".history.lock"), LOCK_TIMEOUT).ok());
    let mut index = read_index(&index_path);
    let mut fresh = BTreeMap::new();
    let mut changed = false;
    for path in rollout::files(store.codex_home()) {
        let key = path.to_string_lossy().into_owned();
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let (size, mtime) = (meta.len(), rollout::mtime(&path).unwrap_or(0));
        let entry = match index.files.remove(&key) {
            Some(e) if e.size == size && e.mtime == mtime => e,
            _ => {
                changed = true;
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                Entry {
                    size,
                    mtime,
                    session: summarise(&text, mtime),
                }
            }
        };
        fresh.insert(key, entry);
    }
    // Rollouts that went away (deleted, or moved to archived_sessions under a new path).
    changed |= !index.files.is_empty();
    let index = Index {
        version: INDEX_VERSION,
        files: fresh,
    };
    if changed && let Err(e) = write_index(&index_path, &index) {
        log::warn!("could not save the Codex rollout index: {e}");
    }
    let mut out: Vec<Session> = index.files.into_values().map(|e| e.session).collect();
    // The same session can sit in sessions/ and archived_sessions/ while Codex moves it.
    out.sort_by(|a, b| (a.id.as_str(), a.started).cmp(&(b.id.as_str(), b.started)));
    out.dedup_by(|a, b| !a.id.is_empty() && a.id == b.id);
    out
}

fn read_index(path: &Path) -> Index {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    match serde_json::from_str::<Index>(&text) {
        Ok(index) if index.version == INDEX_VERSION => index,
        _ => Index::default(),
    }
}

fn write_index(path: &Path, index: &Index) -> crate::Result<()> {
    let text = serde_json::to_string(index)?;
    fsutil::atomic_write_text(path, &text, WriteOptions::default())?;
    Ok(())
}

/// Whether a session whose `session_meta` names this creator is `account`'s.
pub(super) fn created_by(
    account: &super::Account,
    account_id: &Option<String>,
    user_id: &Option<String>,
) -> bool {
    account.credential == Kind::ChatGpt
        && account.account_id == *account_id
        && (user_id.is_none() || account.user_id == *user_id)
}

/// Who a session belongs to: `(slot, approximate)`.
pub fn owner(
    session: &Session,
    accounts: &[super::Account],
    switches: &[(i64, i64)],
) -> (Option<i64>, bool) {
    if session.account_id.is_some() || session.user_id.is_some() {
        let found = accounts
            .iter()
            .find(|a| created_by(a, &session.account_id, &session.user_id));
        return (found.map(|a| a.num), false);
    }
    let active = switches
        .iter()
        .rev()
        .find(|(at, _)| *at <= session.started)
        .map(|(_, num)| *num);
    (active, active.is_some())
}

/// The sessions as report rows, from `since` on. `Tokens.input` leaves out the cached part (it is
/// `cache_read`), as the shared report counts them; reasoning is already in `output`.
pub fn rows(store: &CodexStore, since: i64) -> Vec<(Row, u64)> {
    let accounts = store.list().map(|(a, _)| a).unwrap_or_default();
    let switches = store.switches();
    let mut out = Vec::new();
    for session in sessions(store) {
        let (account, approximate) = owner(&session, &accounts, &switches);
        for b in session.buckets.iter().filter(|b| b.hour >= since - HOUR) {
            let row = Row {
                hour: b.hour,
                account,
                approximate,
                project: session.cwd.clone(),
                session: session.id.clone(),
                model: b.model.clone(),
                replies: b.replies,
                tokens: Tokens {
                    input: b.input.saturating_sub(b.cached_input),
                    output: b.output,
                    cache_read: b.cached_input,
                    ..Tokens::default()
                },
            };
            out.push((row, b.reasoning));
        }
    }
    out
}

/// `usage --json`: the shared report's shape, plus the token kinds Codex names (`cachedInput`,
/// `reasoning`), `provider: "codex"` and `estimate: true` (plans are not billed per token).
pub fn report_json(rows: &[(Row, u64)], q: &Query) -> Value {
    let plain: Vec<Row> = rows.iter().map(|(r, _)| r.clone()).collect();
    let mut payload = report::report(&plain, q);
    let tz = jiff::tz::TimeZone::system();
    let mut reasoning: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_reasoning = 0;
    for (r, n) in rows {
        if q.account.is_some() && r.account != q.account {
            continue;
        }
        if q.project
            .as_ref()
            .is_some_and(|p| !r.project.starts_with(p.as_str()))
        {
            continue;
        }
        *reasoning
            .entry(report::group_key(r, q.by, &tz))
            .or_default() += n;
        total_reasoning += n;
    }
    let extend = |row: &mut Value, reasoning: u64| {
        if let Value::Object(m) = row {
            let cached = m.get("cacheRead").cloned().unwrap_or(json!(0));
            m.insert("cachedInput".into(), cached);
            m.insert("reasoning".into(), json!(reasoning));
        }
    };
    if let Some(list) = payload.get_mut("rows").and_then(Value::as_array_mut) {
        for row in list {
            let key = row
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            extend(row, reasoning.get(&key).copied().unwrap_or(0));
        }
    }
    if let Some(total) = payload.get_mut("total") {
        extend(total, total_reasoning);
    }
    if let Value::Object(map) = &mut payload {
        map.insert(
            "pricesAsOf".into(),
            json!(crate::usage_history::pricing::openai_as_of()),
        );
        map.insert("provider".into(), json!("codex"));
        map.insert("estimate".into(), json!(true));
    }
    payload
}

#[cfg(test)]
mod tests;
