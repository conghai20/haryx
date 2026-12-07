//! Recent Codex sessions for `haryx ai --provider codex sessions`, newest first: who ran each one,
//! its last model, and the newest limit reading it saw. A session whose reading shows a window at
//! 100% has hit its limit, and the apps offer to continue it on another account (`handoff`).
//!
//! Built on the rollout index in [`super::history`], so a run reads only new or changed rollouts.

use serde_json::{Value, json};

use super::history::{self, Session};
use super::limits::{self, Reading};
use super::{Account, CodexStore};
use crate::json_output::timestamp;

/// Sessions listed when `--limit` is not given.
pub const DEFAULT_LIMIT: usize = 20;
/// A window at or above this percent has hit its limit.
const FULL_PCT: f64 = 100.0;

/// One session, ready to print.
#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub session: Session,
    /// The slot it belongs to, `None` when HaryX can't tell.
    pub account: Option<Account>,
    /// Attributed from the switch log rather than the session's own creator ids.
    pub approximate: bool,
    pub reading: Option<Reading>,
}

impl Recent {
    /// Either window of the newest reading is full.
    pub fn limit_reached(&self) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|r| r.binding_pct().is_some_and(|p| p >= FULL_PCT))
    }
}

/// The `limit` most recently updated sessions under the live `CODEX_HOME`.
pub fn recent(store: &CodexStore, limit: usize) -> Vec<Recent> {
    let accounts = store.list().map(|(a, _)| a).unwrap_or_default();
    let switches = store.switches();
    pick(history::sessions(store), &accounts, &switches, limit)
}

/// Newest first, at most `limit`, each attributed as history attributes it.
pub fn pick(
    mut sessions: Vec<Session>,
    accounts: &[Account],
    switches: &[(i64, i64)],
    limit: usize,
) -> Vec<Recent> {
    sessions.retain(|s| !s.id.is_empty());
    sessions.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.id.cmp(&b.id)));
    sessions.truncate(limit);
    sessions
        .into_iter()
        .map(|session| {
            let (num, approximate) = history::owner(&session, accounts, switches);
            let account = num.and_then(|n| accounts.iter().find(|a| a.num == n).cloned());
            let reading = session
                .limits
                .as_ref()
                .and_then(|l| limits::parse_log(&l.rate_limits, l.at));
            Recent {
                approximate: approximate && account.is_some(),
                account,
                reading,
                session,
            }
        })
        .collect()
}

/// The last path component of a working directory, for a short project name.
fn project_name(cwd: &str) -> Option<String> {
    cwd.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// One session in `sessions --json` (`packages/contracts/haryx/sessions-codex.json`).
pub fn session_json(r: &Recent) -> Value {
    let s = &r.session;
    json!({
        "id": s.id,
        "startedAt": timestamp(s.started as f64),
        "updatedAt": timestamp(s.updated as f64),
        "cwd": if s.cwd.is_empty() { None } else { Some(&s.cwd) },
        "project": project_name(&s.cwd),
        "account": r.account.as_ref().map(|a| json!({
            "num": a.num,
            "alias": a.alias,
            "email": a.email,
        })),
        "approximate": r.approximate,
        "model": s.model,
        "limits": r.reading.as_ref().map(|reading| {
            let mut v = limits::usage_json(reading);
            v["plan"] = json!(reading.plan);
            v
        }),
        "limitReached": r.limit_reached(),
    })
}

/// The whole `sessions --json` payload.
pub fn report_json(sessions: &[Recent]) -> Value {
    json!({
        "schemaVersion": 1,
        "provider": "codex",
        "sessions": sessions.iter().map(session_json).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests;
