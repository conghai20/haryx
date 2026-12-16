//! Grok's, GitHub Copilot's and Kiro's accounts in the background (docs/new-providers-plan.md, task 9): on
//! each refresh interval, their rows of `haryx ai accounts --json` and the alerts they raise, as
//! Codex's (`codex.rs`): a switch (auto-switch, or one made in a terminal), the active account's 80
//! and 95% levels and run-out forecast on each window, a window that recovered, and a sign-in that
//! was revoked. Zed has no usage, so it has no alerts. Keys start `swap:<provider>:<identity>`.

use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::rules::{
    Category, Dedupe, EXHAUSTED_PCT, Notice, RECOVERED_PCT, USAGE_LEVELS, hours_minutes, window_key,
};
use crate::state::AppState;

/// The providers with alerts; their feed rows are read in one call.
pub const PROVIDERS: [&str; 3] = ["grok", "copilot", "kiro"];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    #[serde(default)]
    pub providers: Vec<FeedProvider>,
    #[serde(default)]
    pub accounts: Vec<FeedAccount>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FeedProvider {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedAccount {
    pub provider: String,
    pub num: i64,
    pub label: String,
    pub email: Option<String>,
    #[serde(default)]
    pub active: bool,
    #[serde(default = "yes")]
    pub signed_in: bool,
    #[serde(default)]
    pub windows: Vec<FeedWindow>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedWindow {
    pub kind: String,
    pub label: String,
    pub pct: Option<f64>,
    pub resets_at: Option<Timestamp>,
    pub expected_pct: Option<f64>,
    pub projected_exhaustion_at: Option<Timestamp>,
    pub will_last_to_reset: Option<bool>,
}

impl FeedAccount {
    /// Stable across renames and renumbering: the email (Copilot's GitHub login), else the slot.
    fn identity(&self) -> String {
        self.email
            .clone()
            .unwrap_or_else(|| format!("num-{}", self.num))
    }

    fn key(&self) -> String {
        format!("swap:{}:{}", self.provider, self.identity())
    }
}

/// "month" for a window labelled "Month": the words the alerts use.
fn span(w: &FeedWindow) -> String {
    match w.kind.as_str() {
        "day" => "daily".into(),
        "week" => "weekly".into(),
        "month" => "monthly".into(),
        _ => w.label.to_lowercase(),
    }
}

/// One provider's notices from two feed readings of its accounts.
pub fn notices(
    name: &str,
    previous: &[FeedAccount],
    current: &[FeedAccount],
    now: Timestamp,
) -> Vec<Notice> {
    let mut out = Vec::new();
    if let (Some(active), Some(before)) = (
        current.iter().find(|a| a.active),
        previous.iter().find(|a| a.active),
    ) && before.identity() != active.identity()
    {
        out.push(Notice {
            key: format!("{}:switch:{}", active.key(), now.as_second()),
            category: Category::Switched,
            title: format!("{name} switched to {}", active.label),
            body: format!(
                "From {}. New {name} sessions use {}.",
                before.label, active.label
            ),
        });
    }
    for account in current {
        if !account.signed_in {
            out.push(Notice {
                key: format!("{}:signed-out", account.key()),
                category: Category::Login,
                title: format!("{} is signed out of {name}", account.label),
                body: format!("Open HaryX and choose Sign in again on its {name} card."),
            });
            continue;
        }
        if account.active {
            out.extend(usage_notices(name, account, now));
        }
        if let Some(before) = previous.iter().find(|p| p.key() == account.key()) {
            out.extend(reset_notices(name, before, account));
        }
    }
    out
}

fn usage_notices(name: &str, a: &FeedAccount, now: Timestamp) -> Vec<Notice> {
    let mut out = Vec::new();
    for w in &a.windows {
        let Some(pct) = w.pct else { continue };
        let (label, reset_key) = (span(w), window_key(w.resets_at));
        if let Some(level) = USAGE_LEVELS.iter().rev().find(|l| pct >= **l) {
            let reset = w
                .resets_at
                .map(|r| r.as_second() - now.as_second())
                .filter(|left| *left > 0)
                .map(|left| format!(" Resets in {}.", hours_minutes(left)))
                .unwrap_or_default();
            out.push(Notice {
                key: format!("{}:usage:{}:{level}:{reset_key}", a.key(), w.kind),
                category: Category::Usage,
                title: format!("{name} {} at {}% of {label} limit", a.label, pct as i64),
                body: format!("Crossed {level}%.{reset}"),
            });
        }
        let ahead = w.expected_pct.is_none_or(|e| pct > e);
        if ahead
            && w.will_last_to_reset == Some(false)
            && let Some(run_out) = w.projected_exhaustion_at
        {
            out.push(Notice {
                key: format!("{}:pace:{}:{reset_key}", a.key(), w.kind),
                category: Category::Usage,
                title: format!("{name} {} may run out early", a.label),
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

fn reset_notices(name: &str, before: &FeedAccount, after: &FeedAccount) -> Vec<Notice> {
    after
        .windows
        .iter()
        .filter_map(|new| {
            let old = before.windows.iter().find(|w| w.kind == new.kind)?;
            let (o, n) = (old.pct?, new.pct?);
            (o >= EXHAUSTED_PCT && n < RECOVERED_PCT).then(|| Notice {
                key: format!(
                    "{}:reset:{}:{}",
                    after.key(),
                    new.kind,
                    window_key(old.resets_at)
                ),
                category: Category::Reset,
                title: format!("{name} {} is ready again", after.label),
                body: format!("Its {} limit has reset ({}% used).", span(new), n as i64),
            })
        })
        .collect()
}

/// The last reading per provider and the notices already shown; separate from Claude's and Codex's.
#[derive(Default)]
pub struct SwapWatch {
    previous: Mutex<Option<Vec<FeedAccount>>>,
    dedupe: Mutex<Dedupe>,
}

/// Start the poll. It ends with the app.
pub fn start(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            tick(&handle);
            let interval = handle.state::<Arc<AppState>>().prefs().refresh_interval();
            std::thread::sleep(interval);
        }
    });
}

/// One poll. A haryx without these providers fails the read, and nothing is shown.
fn tick(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let Ok(cli) = state.cli() else { return };
    let only = PROVIDERS.join(",");
    let Ok(value) = cli.json(&["ai", "accounts", "--only", &only, "--json"]) else {
        return;
    };
    let Ok(feed) = serde_json::from_value::<Feed>(value) else {
        return;
    };
    let watch = app.state::<SwapWatch>();
    let previous = watch
        .previous
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(feed.accounts.clone())
        .unwrap_or_default();
    let now = Timestamp::now();
    let all: Vec<Notice> = feed
        .providers
        .iter()
        .filter(|p| PROVIDERS.contains(&p.id.as_str()))
        .flat_map(|p| {
            let of = |list: &[FeedAccount]| -> Vec<FeedAccount> {
                list.iter()
                    .filter(|a| a.provider == p.id)
                    .cloned()
                    .collect()
            };
            notices(&p.name, &of(&previous), &of(&feed.accounts), now)
        })
        .collect();
    let fresh = watch
        .dedupe
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .fresh(all);
    let prefs = state.prefs();
    for notice in fresh.into_iter().filter(|n| prefs.notifies(n.category)) {
        crate::notify::show(app, &notice.title, &notice.body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../../packages/contracts/haryx/accounts-all.json");

    fn now() -> Timestamp {
        "2026-12-01T00:00:00Z".parse().unwrap()
    }

    fn accounts(provider: &str) -> Vec<FeedAccount> {
        let feed: Feed = serde_json::from_str(FIXTURE).unwrap();
        feed.accounts
            .into_iter()
            .filter(|a| a.provider == provider)
            .collect()
    }

    fn with_pct(mut a: Vec<FeedAccount>, pct: f64) -> Vec<FeedAccount> {
        for w in a.iter_mut().flat_map(|a| a.windows.iter_mut()) {
            w.pct = Some(pct);
        }
        a
    }

    #[test]
    fn the_fixture_decodes_with_zed_windowless() {
        assert_eq!(accounts("grok").len(), 2);
        assert_eq!(accounts("grok")[0].windows[0].kind, "month");
        assert!(accounts("zed").iter().all(|a| a.windows.is_empty()));
        assert!(!accounts("copilot")[1].signed_in);
        assert_eq!(accounts("kiro")[0].windows[0].pct, Some(61.0));
    }

    #[test]
    fn a_signed_out_account_is_announced_and_rearms() {
        let n = notices("GitHub Copilot", &[], &accounts("copilot"), now());
        let out: Vec<_> = n.iter().filter(|n| n.category == Category::Login).collect();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "hubot is signed out of GitHub Copilot");
        let mut dedupe = Dedupe::default();
        assert_eq!(dedupe.fresh(n.clone()).len(), n.len());
        assert!(dedupe.fresh(n.clone()).is_empty());
        dedupe.fresh(Vec::new());
        assert_eq!(dedupe.fresh(n.clone()).len(), n.len());
    }

    #[test]
    fn the_active_account_crosses_its_monthly_levels() {
        let grok = with_pct(accounts("grok"), 96.0);
        let n = notices("Grok", &[], &grok, now());
        let usage: Vec<_> = n.iter().filter(|n| n.category == Category::Usage).collect();
        assert_eq!(usage.len(), 1);
        assert_eq!(usage[0].title, "Grok home at 96% of monthly limit");
        assert!(usage[0].body.starts_with("Crossed 95%."));
        assert!(notices("Grok", &[], &accounts("grok"), now()).is_empty());
    }

    #[test]
    fn a_run_out_forecast_warns_when_ahead_of_pace() {
        let mut grok = accounts("grok");
        let w = &mut grok[0].windows[0];
        w.will_last_to_reset = Some(false);
        w.expected_pct = Some(30.0);
        let n = notices("Grok", &[], &grok, now());
        assert!(n.iter().any(|n| n.title == "Grok home may run out early"));
    }

    #[test]
    fn a_switch_and_a_reset_are_announced() {
        let before = with_pct(accounts("copilot"), 99.0);
        let mut after = with_pct(accounts("copilot"), 10.0);
        after[0].active = false;
        after[1].active = true;
        after[1].signed_in = true;
        let n = notices("GitHub Copilot", &before, &after, now());
        assert!(
            n.iter()
                .any(|n| n.title == "GitHub Copilot switched to hubot")
        );
        assert!(
            n.iter()
                .any(|n| n.category == Category::Reset && n.body.contains("monthly"))
        );
    }
}
