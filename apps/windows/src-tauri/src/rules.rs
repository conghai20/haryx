//! Pure diffing of two `list --json` snapshots into notices: the same rules and thresholds as the macOS
//! app (`apps/macos/Sources/HaryXCore/NotificationRules.swift`).

use std::collections::HashSet;

use jiff::Timestamp;

use crate::models::{Account, CodexAccount, CodexWindow, Session, UsageWindow};

pub const USAGE_LEVELS: [f64; 2] = [80.0, 95.0];
pub const EXHAUSTED_PCT: f64 = 95.0;
pub const RECOVERED_PCT: f64 = 50.0;
/// Warn this long before a stored login expires.
pub const EXPIRY_WARNING_S: i64 = 3 * 86_400;
/// Notices whose keys carry no time; the notifier re-arms them once the condition clears.
pub const REARMING_PREFIXES: [&str; 2] = ["relogin:", "plan:"];
/// Codex notices are keyed `codex:<identity>:…` (Grok's and Copilot's `swap:<provider>:<identity>:…`);
/// these endings re-arm as [`REARMING_PREFIXES`] do.
pub const CODEX_REARMING_SUFFIXES: [&str; 1] = [":signed-out"];
/// A session that ends is announced only if it ran this long (macOS `Prefs.sessionMinSeconds`).
pub const SESSION_MIN_S: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Switched,
    Usage,
    Login,
    Reset,
    Session,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Dedupe key: the same condition in the same reset window fires once.
    pub key: String,
    pub category: Category,
    pub title: String,
    pub body: String,
}

/// Minute precision: reset times jitter by sub-seconds between polls.
pub(crate) fn window_key(at: Option<Timestamp>) -> String {
    at.map_or_else(
        || "-".to_string(),
        |t| ((t.as_second() as f64) / 60.0).round().to_string(),
    )
}

pub fn evaluate(previous: &[Account], current: &[Account], now: Timestamp) -> Vec<Notice> {
    let mut notices = Vec::new();
    if let (Some(active), Some(before)) = (
        current.iter().find(|a| a.active),
        previous.iter().find(|a| a.active),
    ) && before.identity_key() != active.identity_key()
    {
        notices.push(Notice {
            key: format!("switch:{}:{}", active.identity_key(), now.as_second()),
            category: Category::Switched,
            title: format!("Switched to {}", active.display_name()),
            body: format!("From {}. {}", before.display_name(), usage_line(active)),
        });
    }
    for account in current {
        let name = account.display_name();
        let id = account.identity_key();
        if account.active {
            notices.extend(usage_notices(account));
        }
        if account.usage_status == "relogin_required" {
            notices.push(Notice {
                key: format!("relogin:{id}"),
                category: Category::Login,
                title: format!("{name} needs a re-login"),
                body: "Open HaryX and choose Sign in again for this account.".into(),
            });
        }
        if let Some(exp) = account.login_expires_at {
            let left = exp.as_second() - now.as_second();
            if left > 0 && left < EXPIRY_WARNING_S {
                notices.push(Notice {
                    key: format!("expiry:{id}:{}", exp.as_second()),
                    category: Category::Login,
                    title: format!("{name} login expires soon"),
                    body: format!(
                        "Expires in {}. Sign in again to renew it.",
                        days_hours(left)
                    ),
                });
            }
        }
        if account.plan.as_ref().and_then(|p| p.expired) == Some(true) {
            notices.push(Notice {
                key: format!("plan:{id}"),
                category: Category::Login,
                title: format!("{name} plan expired"),
                body: "Its subscription is no longer active.".into(),
            });
        }
        if let Some(before) = previous.iter().find(|p| p.identity_key() == id) {
            notices.extend(reset_notices(before, account));
        }
    }
    notices
}

/// "Claude session finished" for each session in `previous` that is gone from `current` after
/// running at least [`SESSION_MIN_S`]. `now_ms` and `startedAt` are Unix milliseconds.
pub fn ended_sessions(
    previous: &[Session],
    current: &[Session],
    accounts: &[Account],
    now_ms: i64,
) -> Vec<Notice> {
    previous
        .iter()
        .filter(|p| !current.iter().any(|c| c.pid == p.pid))
        .filter_map(|p| {
            let ran = (now_ms - p.started_at) / 1000;
            if ran < SESSION_MIN_S {
                return None;
            }
            let who = p
                .account
                .and_then(|n| accounts.iter().find(|a| a.number == n))
                .map_or("Claude", Account::display_name);
            let folder = if p.cwd.is_empty() {
                String::new()
            } else {
                format!(" · {}", p.cwd)
            };
            Some(Notice {
                key: format!("session:{}:{}", p.pid, p.started_at),
                category: Category::Session,
                title: "Claude session finished".into(),
                body: format!("{who} · ran {}{folder}", hours_minutes(ran)),
            })
        })
        .collect()
}

/// Points an account's 5-hour usage must climb between two readings, with no Claude session on
/// this computer using it, before "used elsewhere" fires. Same as macOS `elsewhereRisePct`.
pub const ELSEWHERE_RISE_PCT: f64 = 10.0;

/// "Used elsewhere": accounts whose 5-hour usage rose by [`ELSEWHERE_RISE_PCT`] or more in the same
/// window while no session here ran on them (`local`: account numbers seen in sessions since the
/// previous reading). claude.ai, another computer or a teammate on a shared account did that.
pub fn usage_elsewhere(
    previous: &[Account],
    current: &[Account],
    local: &HashSet<i64>,
) -> Vec<Notice> {
    current
        .iter()
        .filter(|a| !local.contains(&a.number))
        .filter_map(|a| {
            let before = previous
                .iter()
                .find(|p| p.identity_key() == a.identity_key())?;
            let (old, new) = (
                before.usage.as_ref()?.five_hour.as_ref()?,
                a.usage.as_ref()?.five_hour.as_ref()?,
            );
            let (o, n) = (old.pct?, new.pct?);
            let reset_key = window_key(new.resets_at);
            if window_key(old.resets_at) != reset_key || n - o < ELSEWHERE_RISE_PCT {
                return None;
            }
            Some(Notice {
                key: format!("elsewhere:{}:{reset_key}", a.identity_key()),
                category: Category::Usage,
                title: format!("{} used elsewhere", a.display_name()),
                body: format!(
                    "5-hour usage rose from {}% to {}% with no Claude session on this PC.",
                    o as i64, n as i64
                ),
            })
        })
        .collect()
}

/// What a session waits on the user for, in words, or `None` when it is not waiting on them.
/// Claude Code's `waitingFor` names the prompt; a plain "dialog open" (the user is already in it)
/// does not count. Without `waitingFor`, `status: "waiting"` does.
pub fn waiting_reason(s: &Session) -> Option<&'static str> {
    match s.waiting_for.as_deref() {
        Some("dialog open") => None,
        Some("permission prompt") => Some("asks for permission"),
        Some("input needed") => Some("needs your input"),
        Some("sandbox request") => Some("asks for network access"),
        Some("worker request") => Some("a worker asks for approval"),
        Some("goal proposal") => Some("proposes a goal"),
        Some(_) => Some("is waiting for you"),
        None => (s.status.as_deref() == Some("waiting")).then_some("is waiting for you"),
    }
}

/// "Claude needs you" for each session that starts waiting on the user since `previous`. A session
/// first seen already waiting is quiet, so launching the app does not replay old prompts.
pub fn waiting_sessions(
    previous: &[Session],
    current: &[Session],
    accounts: &[Account],
) -> Vec<Notice> {
    current
        .iter()
        .filter_map(|c| {
            let reason = waiting_reason(c)?;
            let before = previous.iter().find(|p| p.pid == c.pid)?;
            if waiting_reason(before).is_some() {
                return None;
            }
            let who = c
                .account
                .and_then(|n| accounts.iter().find(|a| a.number == n))
                .map_or("Claude", Account::display_name);
            let folder = if c.cwd.is_empty() {
                String::new()
            } else {
                format!(" · {}", c.cwd)
            };
            Some(Notice {
                key: format!("waiting:{}:{}", c.pid, c.started_at),
                category: Category::Session,
                title: "Claude needs you".into(),
                body: format!("{who} {reason}{folder}"),
            })
        })
        .collect()
}

/// "1 hr, 5 min" / "12 min", as macOS's abbreviated hours-and-minutes duration.
pub(crate) fn hours_minutes(seconds: i64) -> String {
    match (seconds / 3_600, (seconds % 3_600) / 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} hr"),
        (h, m) => format!("{h} hr, {m} min"),
    }
}

fn windows(a: &Account) -> [(&'static str, Option<&UsageWindow>); 2] {
    let usage = a.usage.as_ref();
    [
        ("5-hour", usage.and_then(|u| u.five_hour.as_ref())),
        ("weekly", usage.and_then(|u| u.seven_day.as_ref())),
    ]
}

fn usage_notices(a: &Account) -> Vec<Notice> {
    let mut out = Vec::new();
    for (label, window) in windows(a) {
        let Some(window) = window else { continue };
        let Some(pct) = window.pct else { continue };
        let reset_key = window_key(window.resets_at);
        if let Some(level) = USAGE_LEVELS.iter().rev().find(|l| pct >= **l) {
            let reset = window
                .countdown
                .as_ref()
                .map(|c| format!(" Resets in {c}."))
                .unwrap_or_default();
            out.push(Notice {
                key: format!("usage:{}:{label}:{level}:{reset_key}", a.identity_key()),
                category: Category::Usage,
                title: format!("{} at {}% of {label} limit", a.display_name(), pct as i64),
                body: format!("Crossed {level}%.{reset}"),
            });
        }
        if window.ahead_of_pace == Some(true)
            && window.will_last_to_reset == Some(false)
            && let Some(run_out) = window.projected_exhaustion_at
        {
            out.push(Notice {
                key: format!("pace:{}:{label}:{reset_key}", a.identity_key()),
                category: Category::Usage,
                title: format!("{} may run out early", a.display_name()),
                body: format!(
                    "At this pace the {label} quota runs out {}, before it resets.",
                    run_out
                        .to_zoned(jiff::tz::TimeZone::system())
                        .strftime("%b %-d %H:%M")
                ),
            });
        }
    }
    out
}

fn reset_notices(before: &Account, after: &Account) -> Vec<Notice> {
    windows(before)
        .into_iter()
        .zip(windows(after))
        .filter_map(|((label, old), (_, new))| {
            let (o, n) = (old?.pct?, new?.pct?);
            (o >= EXHAUSTED_PCT && n < RECOVERED_PCT).then(|| Notice {
                key: format!(
                    "reset:{}:{label}:{}",
                    after.identity_key(),
                    window_key(old.and_then(|w| w.resets_at))
                ),
                category: Category::Reset,
                title: format!("{} is ready again", after.display_name()),
                body: format!("Its {label} quota has reset ({}% used).", n as i64),
            })
        })
        .collect()
}

pub fn usage_line(a: &Account) -> String {
    let parts: Vec<String> = [("5h", windows(a)[0].1), ("7d", windows(a)[1].1)]
        .into_iter()
        .filter_map(|(label, w)| {
            w.and_then(|w| w.pct)
                .map(|p| format!("{label} {}%", p as i64))
        })
        .collect();
    if parts.is_empty() {
        a.status_note().unwrap_or("").to_string()
    } else {
        parts.join(" · ")
    }
}

fn days_hours(seconds: i64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    match (days, hours) {
        (0, h) => format!("{}h", h.max(1)),
        (d, 0) => format!("{d}d"),
        (d, h) => format!("{d}d {h}h"),
    }
}

fn rearms(key: &str) -> bool {
    REARMING_PREFIXES.iter().any(|p| key.starts_with(p))
        || ((key.starts_with("codex:") || key.starts_with("swap:"))
            && CODEX_REARMING_SUFFIXES.iter().any(|s| key.ends_with(s)))
}

/// Codex accounts' notices, as Claude's in [`evaluate`]: a switch (auto-switch, or one made in a
/// terminal), the active account's 5-hour and weekly levels and run-out forecast, a window that
/// recovered, and a sign-in that was revoked. Keys start `codex:<identity>`.
pub fn codex_notices(
    previous: &[CodexAccount],
    current: &[CodexAccount],
    now: Timestamp,
) -> Vec<Notice> {
    let mut notices = Vec::new();
    if let (Some(active), Some(before)) = (
        current.iter().find(|a| a.active),
        previous.iter().find(|a| a.active),
    ) && before.identity_key() != active.identity_key()
    {
        notices.push(Notice {
            key: format!("codex:{}:switch:{}", active.identity_key(), now.as_second()),
            category: Category::Switched,
            title: format!("Codex switched to {}", active.display_name()),
            body: format!(
                "From {}. New Codex sessions use {}. {}",
                before.display_name(),
                active.display_name(),
                codex_usage_line(active)
            )
            .trim_end()
            .to_owned(),
        });
    }
    for account in current {
        let id = account.identity_key();
        if !account.signed_in {
            notices.push(Notice {
                key: format!("codex:{id}:signed-out"),
                category: Category::Login,
                title: format!("{} is signed out of Codex", account.display_name()),
                body: "Open HaryX and choose Sign in again on its Codex card.".into(),
            });
            continue;
        }
        if account.active {
            notices.extend(codex_usage_notices(account, now));
        }
        if let Some(before) = previous.iter().find(|p| p.identity_key() == id) {
            notices.extend(codex_reset_notices(before, account));
        }
    }
    notices
}

fn codex_windows(a: &CodexAccount) -> [(&'static str, Option<&CodexWindow>); 2] {
    let usage = a.usage.as_ref();
    [
        ("5-hour", usage.and_then(|u| u.five_hour.as_ref())),
        ("weekly", usage.and_then(|u| u.seven_day.as_ref())),
    ]
}

fn codex_usage_notices(a: &CodexAccount, now: Timestamp) -> Vec<Notice> {
    let id = a.identity_key();
    let name = a.display_name();
    let mut out = Vec::new();
    for (label, window) in codex_windows(a) {
        let Some(window) = window else { continue };
        let Some(pct) = window.utilization else {
            continue;
        };
        let reset_key = window_key(window.resets_at);
        if let Some(level) = USAGE_LEVELS.iter().rev().find(|l| pct >= **l) {
            let reset = window
                .resets_at
                .map(|r| r.as_second() - now.as_second())
                .filter(|left| *left > 0)
                .map(|left| format!(" Resets in {}.", hours_minutes(left)))
                .unwrap_or_default();
            out.push(Notice {
                key: format!("codex:{id}:usage:{label}:{level}:{reset_key}"),
                category: Category::Usage,
                title: format!("Codex {name} at {}% of {label} limit", pct as i64),
                body: format!("Crossed {level}%.{reset}"),
            });
        }
        let ahead = window.expected_pct.is_none_or(|e| pct > e);
        if ahead
            && window.will_last_to_reset == Some(false)
            && let Some(run_out) = window.projected_exhaustion_at
        {
            out.push(Notice {
                key: format!("codex:{id}:pace:{label}:{reset_key}"),
                category: Category::Usage,
                title: format!("Codex {name} may run out early"),
                body: format!(
                    "At this pace the {label} limit runs out {}, before it resets.",
                    run_out
                        .to_zoned(jiff::tz::TimeZone::system())
                        .strftime("%b %-d %H:%M")
                ),
            });
        }
    }
    out
}

fn codex_reset_notices(before: &CodexAccount, after: &CodexAccount) -> Vec<Notice> {
    codex_windows(before)
        .into_iter()
        .zip(codex_windows(after))
        .filter_map(|((label, old), (_, new))| {
            let (o, n) = (old?.utilization?, new?.utilization?);
            (o >= EXHAUSTED_PCT && n < RECOVERED_PCT).then(|| Notice {
                key: format!(
                    "codex:{}:reset:{label}:{}",
                    after.identity_key(),
                    window_key(old.and_then(|w| w.resets_at))
                ),
                category: Category::Reset,
                title: format!("Codex {} is ready again", after.display_name()),
                body: format!("Its {label} limit has reset ({}% used).", n as i64),
            })
        })
        .collect()
}

/// "5h 40% · 7d 10%", or "" when Codex sent no readings (API keys).
pub fn codex_usage_line(a: &CodexAccount) -> String {
    let [(_, five), (_, week)] = codex_windows(a);
    [("5h", five), ("7d", week)]
        .into_iter()
        .filter_map(|(label, w)| {
            w.and_then(|w| w.utilization)
                .map(|p| format!("{label} {}%", p as i64))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The notice for `repair --json` putting the active account back after a running Codex session
/// signed in as another one (the plan's words). `names` maps slot numbers to display names.
pub fn codex_repair_notice(
    repair: &crate::models::CodexRepair,
    name: impl Fn(i64) -> String,
    now: Timestamp,
) -> Option<Notice> {
    if repair.result != "reinstalled" {
        return None;
    }
    let (intruder, active) = (name(repair.intruder?), name(repair.active?));
    Some(Notice {
        key: format!("codex:{active}:repair:{}", now.as_second()),
        category: Category::Switched,
        title: "Codex signed back in".into(),
        body: format!(
            "A running Codex session signed back in as {intruder}; HaryX switched it back to {active}. Restart that session to use {active}."
        ),
    })
}

/// Remembers which notices already fired, so each condition notifies once.
#[derive(Debug, Default)]
pub struct Dedupe {
    seen: std::collections::HashSet<String>,
}

impl Dedupe {
    /// The notices not shown before. Re-arming notices that are no longer present are forgotten, so
    /// they fire again if the condition comes back.
    pub fn fresh(&mut self, notices: Vec<Notice>) -> Vec<Notice> {
        let present: std::collections::HashSet<&str> =
            notices.iter().map(|n| n.key.as_str()).collect();
        self.seen
            .retain(|k| !rearms(k) || present.contains(k.as_str()));
        notices
            .into_iter()
            .filter(|n| self.seen.insert(n.key.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(json: &str) -> Account {
        serde_json::from_str(json).unwrap()
    }

    fn now() -> Timestamp {
        "2026-11-24T00:00:00Z".parse().unwrap()
    }

    #[test]
    fn switch_is_announced_with_the_new_usage() {
        let a = account(r#"{"number":1,"email":"a@x.com","active":true,"usageStatus":"ok"}"#);
        let b = account(
            r#"{"number":2,"email":"b@x.com","alias":"work","active":true,"usageStatus":"ok",
               "usage":{"fiveHour":{"pct":12.0},"sevenDay":{"pct":40.0}}}"#,
        );
        let n = evaluate(&[a], &[b], now());
        assert_eq!(n[0].category, Category::Switched);
        assert_eq!(n[0].title, "Switched to work");
        assert_eq!(n[0].body, "From a@x.com. 5h 12% · 7d 40%");
    }

    #[test]
    fn usage_fires_at_the_highest_crossed_level_for_the_active_account_only() {
        let hot = r#"{"number":1,"email":"a@x.com","active":ACTIVE,"usageStatus":"ok",
            "usage":{"fiveHour":{"pct":96.0,"countdown":"40m","resetsAt":"2026-11-24T01:00:00Z"}}}"#;
        let active = account(&hot.replace("ACTIVE", "true"));
        let notices = evaluate(&[], &[active], now());
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title, "a@x.com at 96% of 5-hour limit");
        assert_eq!(notices[0].body, "Crossed 95%. Resets in 40m.");
        let idle = account(&hot.replace("ACTIVE", "false"));
        assert!(evaluate(&[], &[idle], now()).is_empty());
    }

    #[test]
    fn reset_fires_when_an_exhausted_window_recovers() {
        let before = account(
            r#"{"number":1,"email":"a@x.com","usageStatus":"ok","usage":{"fiveHour":{"pct":99.0}}}"#,
        );
        let after = account(
            r#"{"number":1,"email":"a@x.com","usageStatus":"ok","usage":{"fiveHour":{"pct":3.0}}}"#,
        );
        let n = evaluate(&[before], &[after], now());
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].category, Category::Reset);
        assert_eq!(n[0].body, "Its 5-hour quota has reset (3% used).");
    }

    #[test]
    fn login_expiry_warns_inside_three_days() {
        let soon = account(
            r#"{"number":1,"email":"a@x.com","usageStatus":"ok","loginExpiresAt":"2026-11-25T06:00:00Z"}"#,
        );
        let n = evaluate(&[], &[soon], now());
        assert_eq!(n[0].title, "a@x.com login expires soon");
        assert_eq!(n[0].body, "Expires in 1d 6h. Sign in again to renew it.");
        let later = account(
            r#"{"number":1,"email":"a@x.com","usageStatus":"ok","loginExpiresAt":"2026-12-24T00:00:00Z"}"#,
        );
        assert!(evaluate(&[], &[later], now()).is_empty());
    }

    #[test]
    fn dedupe_fires_once_and_rearms_relogin_when_it_clears() {
        let relogin = account(r#"{"number":1,"email":"a@x.com","usageStatus":"relogin_required"}"#);
        let fine = account(r#"{"number":1,"email":"a@x.com","usageStatus":"ok"}"#);
        let mut dedupe = Dedupe::default();
        assert_eq!(
            dedupe
                .fresh(evaluate(&[], std::slice::from_ref(&relogin), now()))
                .len(),
            1
        );
        assert!(
            dedupe
                .fresh(evaluate(&[], std::slice::from_ref(&relogin), now()))
                .is_empty()
        );
        assert!(dedupe.fresh(evaluate(&[], &[fine], now())).is_empty());
        assert_eq!(dedupe.fresh(evaluate(&[], &[relogin], now())).len(), 1);
    }

    fn session(pid: i64, account: Option<i64>, started_at: i64, cwd: &str) -> Session {
        Session {
            pid,
            account,
            email: String::new(),
            profile: "default".into(),
            session_id: String::new(),
            cwd: cwd.into(),
            started_at,
            status: None,
            waiting_for: None,
        }
    }

    #[test]
    fn usage_rising_with_no_session_here_is_announced() {
        let at = |pct: f64| {
            account(&format!(
                r#"{{"number":2,"email":"b@x.com","alias":"work","usageStatus":"ok","usage":{{"fiveHour":{{"pct":{pct},"resetsAt":"2026-11-24T03:00:00Z"}}}}}}"#
            ))
        };
        let none = HashSet::new();
        let n = usage_elsewhere(&[at(12.0)], &[at(30.0)], &none);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].title, "work used elsewhere");
        assert_eq!(
            n[0].body,
            "5-hour usage rose from 12% to 30% with no Claude session on this PC."
        );
        assert!(
            usage_elsewhere(&[at(12.0)], &[at(30.0)], &HashSet::from([2])).is_empty(),
            "a session here explains it"
        );
        assert!(
            usage_elsewhere(&[at(12.0)], &[at(18.0)], &none).is_empty(),
            "small rises are quiet"
        );
        let next_window = account(
            r#"{"number":2,"email":"b@x.com","alias":"work","usageStatus":"ok","usage":{"fiveHour":{"pct":40,"resetsAt":"2026-11-24T08:00:00Z"}}}"#,
        );
        assert!(
            usage_elsewhere(&[at(12.0)], &[next_window], &none).is_empty(),
            "a new window is not a rise"
        );
    }

    fn waiting(s: &Session, status: &str, waiting_for: Option<&str>) -> Session {
        Session {
            status: Some(status.into()),
            waiting_for: waiting_for.map(String::from),
            ..s.clone()
        }
    }

    #[test]
    fn a_session_that_starts_waiting_on_the_user_is_announced_once() {
        let work = account(r#"{"number":2,"email":"b@x.com","alias":"work","usageStatus":"ok"}"#);
        let busy = waiting(&session(7, Some(2), 0, r"C:\codepp"), "busy", None);
        let asks = waiting(&busy, "waiting", Some("permission prompt"));
        let n = waiting_sessions(
            std::slice::from_ref(&busy),
            std::slice::from_ref(&asks),
            std::slice::from_ref(&work),
        );
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].category, Category::Session);
        assert_eq!(n[0].title, "Claude needs you");
        assert_eq!(n[0].body, r"work asks for permission · C:\codepp");
        assert!(
            waiting_sessions(
                std::slice::from_ref(&asks),
                std::slice::from_ref(&asks),
                std::slice::from_ref(&work)
            )
            .is_empty(),
            "still waiting: quiet"
        );
        assert!(
            waiting_sessions(
                &[],
                std::slice::from_ref(&asks),
                std::slice::from_ref(&work)
            )
            .is_empty(),
            "first seen waiting: quiet"
        );
        let dialog = waiting(&busy, "idle", Some("dialog open"));
        assert!(
            waiting_sessions(
                std::slice::from_ref(&busy),
                &[dialog],
                std::slice::from_ref(&work)
            )
            .is_empty()
        );
        let bare = waiting(&session(8, None, 0, ""), "waiting", None);
        let n = waiting_sessions(&[session(8, None, 0, "")], &[bare], &[work]);
        assert_eq!(n[0].body, "Claude is waiting for you");
    }

    #[test]
    fn a_session_that_ends_after_a_minute_is_announced() {
        let work = account(r#"{"number":2,"email":"b@x.com","alias":"work","usageStatus":"ok"}"#);
        let now = 10_000_000;
        let long = session(7, Some(2), now - 65 * 60 * 1000, r"C:\code\app");
        let short = session(8, Some(2), now - 30 * 1000, "");
        let still = session(9, None, now - 3_600_000, "");
        let n = ended_sessions(
            &[long, short, still.clone()],
            &[still],
            std::slice::from_ref(&work),
            now,
        );
        assert_eq!(n.len(), 1, "short and still-running sessions are quiet");
        assert_eq!(n[0].category, Category::Session);
        assert_eq!(n[0].title, "Claude session finished");
        assert_eq!(n[0].body, r"work · ran 1 hr, 5 min · C:\code\app");
        let unknown = session(5, Some(9), now - 120_000, "");
        let n = ended_sessions(&[unknown], &[], &[work], now);
        assert_eq!(n[0].body, "Claude · ran 2 min");
    }

    fn codex(json: &str) -> CodexAccount {
        serde_json::from_str(json).unwrap()
    }

    fn codex_at(five: f64, week: f64, active: bool) -> CodexAccount {
        codex(&format!(
            r#"{{"num":1,"alias":"home","active":{active},"credential":"chatgpt","email":"a@x.com","signedIn":true,
            "usage":{{"fiveHour":{{"utilization":{five},"resetsAt":"2026-11-24T01:00:00Z"}},
                      "sevenDay":{{"utilization":{week},"resetsAt":"2026-11-30T00:00:00Z"}}}}}}"#
        ))
    }

    #[test]
    fn codex_contract_fixture_raises_no_notices() {
        let text = include_str!("../../../../packages/contracts/haryx/accounts-codex.json");
        let list: crate::models::CodexList = serde_json::from_str(text).unwrap();
        assert!(codex_notices(&list.accounts, &list.accounts, now()).is_empty());
    }

    #[test]
    fn codex_low_quota_fires_once_per_level_keyed_by_identity() {
        let n = codex_notices(&[], &[codex_at(96.0, 10.0, true)], now());
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].category, Category::Usage);
        assert!(
            n[0].key.starts_with("codex:a@x.com:usage:5-hour:95:"),
            "{}",
            n[0].key
        );
        assert_eq!(n[0].title, "Codex home at 96% of 5-hour limit");
        assert_eq!(n[0].body, "Crossed 95%. Resets in 1 hr.");
        let mut dedupe = Dedupe::default();
        assert_eq!(dedupe.fresh(n.clone()).len(), 1);
        assert!(dedupe.fresh(n).is_empty());
    }

    #[test]
    fn codex_alerts_only_the_active_account_s_levels() {
        assert!(codex_notices(&[], &[codex_at(96.0, 96.0, false)], now()).is_empty());
    }

    #[test]
    fn codex_run_out_forecast_warns_before_the_reset() {
        let a = codex(
            r#"{"num":1,"active":true,"email":"a@x.com","usage":{"sevenDay":{"utilization":60,
            "resetsAt":"2026-11-30T00:00:00Z","expectedPct":30,"projectedExhaustionAt":"2026-11-27T00:00:00Z",
            "willLastToReset":false}}}"#,
        );
        let n = codex_notices(&[], &[a], now());
        assert_eq!(n.len(), 1);
        assert!(n[0].key.starts_with("codex:a@x.com:pace:weekly:"));
        assert_eq!(n[0].title, "Codex a@x.com may run out early");
    }

    #[test]
    fn codex_on_pace_window_does_not_forecast_a_run_out() {
        let a = codex(
            r#"{"num":1,"active":true,"email":"a@x.com","usage":{"sevenDay":{"utilization":20,
            "expectedPct":30,"projectedExhaustionAt":"2026-11-27T00:00:00Z","willLastToReset":false}}}"#,
        );
        assert!(codex_notices(&[], &[a], now()).is_empty());
    }

    #[test]
    fn codex_reset_fires_when_an_exhausted_window_recovers() {
        let n = codex_notices(
            &[codex_at(97.0, 10.0, false)],
            &[codex_at(5.0, 10.0, false)],
            now(),
        );
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].category, Category::Reset);
        assert_eq!(n[0].title, "Codex home is ready again");
    }

    #[test]
    fn codex_switch_is_announced_with_the_new_usage() {
        let old = codex(r#"{"num":1,"active":true,"email":"a@x.com"}"#);
        let new = codex_at(40.0, 10.0, true);
        let mut new = new;
        new.email = Some("b@x.com".into());
        new.num = 2;
        let n = codex_notices(&[old], &[new], now());
        assert_eq!(n[0].category, Category::Switched);
        assert_eq!(n[0].title, "Codex switched to home");
        assert_eq!(
            n[0].body,
            "From a@x.com. New Codex sessions use home. 5h 40% · 7d 10%"
        );
    }

    #[test]
    fn codex_signed_out_rearms_after_signing_in_again() {
        let out = codex(r#"{"num":2,"email":"b@x.com","signedIn":false}"#);
        let back = codex(r#"{"num":2,"email":"b@x.com","signedIn":true}"#);
        let mut dedupe = Dedupe::default();
        let n = dedupe.fresh(codex_notices(&[], std::slice::from_ref(&out), now()));
        assert_eq!(n[0].key, "codex:b@x.com:signed-out");
        assert!(
            dedupe
                .fresh(codex_notices(&[], std::slice::from_ref(&out), now()))
                .is_empty()
        );
        assert!(dedupe.fresh(codex_notices(&[], &[back], now())).is_empty());
        assert_eq!(dedupe.fresh(codex_notices(&[], &[out], now())).len(), 1);
    }

    #[test]
    fn codex_repair_notice_uses_the_plan_s_words() {
        let r: crate::models::CodexRepair =
            serde_json::from_str(r#"{"result":"reinstalled","intruder":2,"active":1}"#).unwrap();
        let name = |n: i64| {
            if n == 1 {
                "home".to_owned()
            } else {
                "work".to_owned()
            }
        };
        let n = codex_repair_notice(&r, name, now()).unwrap();
        assert_eq!(
            n.body,
            "A running Codex session signed back in as work; HaryX switched it back to home. Restart that session to use home."
        );
        let clean: crate::models::CodexRepair =
            serde_json::from_str(r#"{"result":"clean"}"#).unwrap();
        assert!(codex_repair_notice(&clean, name, now()).is_none());
    }
}
