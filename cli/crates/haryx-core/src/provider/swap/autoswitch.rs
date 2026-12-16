//! The auto-switch policy of the swap tools with usage readings (Grok, GitHub Copilot CLI, Kiro; plan:
//! `docs/new-providers-plan.md`, Design), the same rule as Codex's: off by default; when the active
//! account's tightest window reaches the threshold, switch to the signed-in account with the most
//! left. A switch changes what new sessions use; running CLI sessions keep their account until
//! restarted (the switch reports them). Zed has no usage, so it has no policy.
//!
//! A Grok target whose access token is near expiry is refreshed first, through
//! [`super::refresh::fresh_sign_in`] (the switch lock and the refresh lease): a target this machine
//! may not refresh, or whose refresh token is spent, is passed over for the next best.
//!
//! An editor app (Kiro) is never quit by auto-switch: while it is open the switch waits, and the
//! background pass tells the user once which account it would move to (close the app, or switch
//! with `--reopen`). It switches on the next pass after the app is closed.

use serde::{Deserialize, Serialize};

use super::listing::UsageBySlot;
use super::refresh::{RefreshError, fresh_sign_in};
use super::store::Account;
use super::switch::{self, Swap, SwitchOptions, Switched};
use crate::Result;
use crate::provider::Provider;

/// The default threshold, in percent (Codex's).
pub const DEFAULT_THRESHOLD: f64 = 95.0;
/// The thresholds `auto --threshold` takes.
pub const THRESHOLD_RANGE: std::ops::RangeInclusive<f64> = 50.0..=100.0;
/// How often the background agent reads usage while auto-switch is on.
pub const BACKGROUND_EVERY_S: i64 = 300;
const BACKGROUND_MARK: &str = "autoswitch-checked-at";
/// The switch last held back by an open app (`<from>:<to>`), so it is told only once.
const HELD_MARK: &str = "autoswitch-held";

/// One tool's policy, kept in its `accounts.json`. Off until the user turns it on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub auto_switch: bool,
    #[serde(default = "default_threshold")]
    pub threshold: f64,
}

fn default_threshold() -> f64 {
    DEFAULT_THRESHOLD
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            auto_switch: false,
            threshold: DEFAULT_THRESHOLD,
        }
    }
}

/// Whether a tool has an auto-switch policy: the tools with usage readings.
pub fn supported(provider: Provider) -> bool {
    matches!(
        provider,
        Provider::Grok | Provider::Copilot | Provider::Kiro
    )
}

/// Why the policy moved, and where to.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub from: Account,
    pub to: Account,
    /// The active account's tightest window, in percent.
    pub used_pct: f64,
}

/// The tightest window of a slot's reading, in percent used.
fn binding_pct(usage: &UsageBySlot, num: i64) -> Option<f64> {
    let reading = usage.get(&num)?.as_ref().ok()?;
    reading
        .windows
        .iter()
        .map(|w| w.utilization)
        .reduce(f64::max)
}

/// The accounts to move to, best first (most left, then the lower number), or none to stay: off,
/// below the threshold, or no signed-in account with more room that is itself below it.
pub fn candidates(
    accounts: &[Account],
    active: Option<i64>,
    usage: &UsageBySlot,
    settings: &Settings,
) -> Option<(Account, f64, Vec<Account>)> {
    if !settings.auto_switch {
        return None;
    }
    let from = accounts.iter().find(|a| Some(a.num) == active)?;
    let used = binding_pct(usage, from.num)?;
    if used < settings.threshold {
        return None;
    }
    let mut ranked: Vec<(&Account, f64)> = accounts
        .iter()
        .filter(|a| a.num != from.num && a.signed_in)
        .filter_map(|a| binding_pct(usage, a.num).map(|p| (a, p)))
        .filter(|(_, p)| *p < used && *p < settings.threshold)
        .collect();
    ranked.sort_by(|x, y| x.1.total_cmp(&y.1).then(x.0.num.cmp(&y.0.num)));
    let to: Vec<Account> = ranked.into_iter().map(|(a, _)| a.clone()).collect();
    (!to.is_empty()).then(|| (from.clone(), used, to))
}

/// Apply the policy: pick, make sure the pick's sign-in is fresh, and switch.
pub fn check(
    swap: Swap<'_>,
    usage: &UsageBySlot,
    now: i64,
) -> Result<Option<(Decision, Switched)>> {
    let provider = swap.tool.provider();
    if !supported(provider) {
        return Ok(None);
    }
    let settings = swap.store.settings()?;
    let (accounts, active) = swap.store.list()?;
    let Some((from, used_pct, to)) = candidates(&accounts, active, usage, &settings) else {
        return Ok(None);
    };
    if app_open(swap) {
        return Ok(None);
    }
    for target in to {
        match fresh_sign_in(swap.store, swap.tool, &target, now) {
            Ok(_) => {}
            Err(RefreshError::Spent(why) | RefreshError::Transient(why)) => {
                log::info!(
                    "{} auto-switch passes over account #{}: {why}",
                    provider.label(),
                    target.num
                );
                continue;
            }
        }
        let opts = SwitchOptions { reopen: false, now };
        let done = switch::switch(swap, &target.num.to_string(), opts)?;
        let decision = Decision {
            from,
            to: done.account.clone(),
            used_pct,
        };
        return Ok(Some((decision, done)));
    }
    Ok(None)
}

fn name(a: &Account) -> String {
    a.alias
        .clone()
        .or_else(|| a.email.clone())
        .unwrap_or_else(|| format!("account {}", a.num))
}

/// The message for an automatic switch.
pub fn message(provider: Provider, d: &Decision) -> String {
    let label = provider.label();
    let (from, to) = (name(&d.from), name(&d.to));
    format!(
        "{label} auto-switch: {from} is at {:.0}%, switched to {to}. Sessions already running \
         stay on {from} until restarted; new sessions use {to}.",
        d.used_pct
    )
}

/// Whether the tool's editor app is open: auto-switch never quits it.
fn app_open(swap: Swap<'_>) -> bool {
    swap.tool
        .app()
        .is_some_and(|app| !swap.apps.pids(app.processes).is_empty())
}

/// The message for a switch an open app holds back.
pub fn held_message(
    provider: Provider,
    app: &str,
    from: &Account,
    used_pct: f64,
    to: &Account,
) -> String {
    let (label, id) = (provider.label(), provider.name());
    let (from_name, to_name) = (name(from), name(to));
    format!(
        "{label} auto-switch: {from_name} is at {used_pct:.0}%. Close {app} to switch to {to_name}, \
         or run `haryx ai --provider {id} switch {} --reopen`.",
        to.num
    )
}

/// While the app is open and the policy wants to move, the message to show, once per move.
fn held_back(swap: Swap<'_>, usage: &UsageBySlot) -> Result<Option<String>> {
    let mark = swap.store.root().join(HELD_MARK);
    let (accounts, active) = swap.store.list()?;
    let settings = swap.store.settings()?;
    let wanted = candidates(&accounts, active, usage, &settings);
    let (Some(app), Some((from, used_pct, to))) = (swap.tool.app(), wanted) else {
        let _ = std::fs::remove_file(&mark);
        return Ok(None);
    };
    let Some(target) = to.first() else {
        return Ok(None);
    };
    let key = format!("{}:{}", from.num, target.num);
    if std::fs::read_to_string(&mark).is_ok_and(|k| k.trim() == key) {
        return Ok(None);
    }
    std::fs::write(&mark, &key)?;
    Ok(Some(held_message(
        swap.tool.provider(),
        app.name,
        &from,
        used_pct,
        target,
    )))
}

/// Whether the background check is due, by the time the last one recorded.
pub fn background_due(last: Option<i64>, now: i64) -> bool {
    last.is_none_or(|at| now - at >= BACKGROUND_EVERY_S || at > now)
}

/// One background pass for the wake agent's minute: while auto-switch is on, every
/// [`BACKGROUND_EVERY_S`] read usage and switch as `list` does. Returns what to tell the user.
pub fn background(swap: Swap<'_>, now: i64) -> Result<Vec<String>> {
    let provider = swap.tool.provider();
    let (accounts, _) = swap.store.list()?;
    if !supported(provider) || accounts.is_empty() || !swap.store.settings()?.auto_switch {
        return Ok(Vec::new());
    }
    let mark = swap.store.root().join(BACKGROUND_MARK);
    let last = std::fs::read_to_string(&mark)
        .ok()
        .and_then(|t| t.trim().parse().ok());
    if !background_due(last, now) {
        return Ok(Vec::new());
    }
    std::fs::write(&mark, now.to_string())?;
    if let Err(e) = switch::settle(swap) {
        log::debug!("settle before the background check: {e}");
    }
    let usage = super::listing::read_usage(swap.store, swap.tool, &accounts);
    if app_open(swap) {
        return Ok(held_back(swap, &usage)?.into_iter().collect());
    }
    let _ = std::fs::remove_file(swap.store.root().join(HELD_MARK));
    Ok(check(swap, &usage, now)?
        .map(|(d, _)| message(provider, &d))
        .into_iter()
        .collect())
}

#[cfg(test)]
mod tests;
