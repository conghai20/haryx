//! The Codex auto-switch policy (off by default). When the active account's 5-hour or weekly
//! reading reaches the threshold, switch to the signed-in ChatGPT account with the most left.
//! API-key slots join only with `api_keys_as_overflow`, and only when no ChatGPT account has room:
//! they cost money. Running Codex sessions are not interrupted; the switch only changes what new
//! sessions use.

use std::collections::BTreeMap;

use super::limits::Reading;
use super::store::{Account, Settings};
use super::switch::{self, Switched};
use super::{CodexStore, Kind};
use crate::Result;

/// Why the policy picked an account.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub from: Account,
    pub to: Account,
    /// The active account's fuller window, in percent.
    pub used_pct: f64,
}

/// The account to move to, or `None` to stay.
pub fn decide(
    accounts: &[Account],
    active: Option<i64>,
    readings: &BTreeMap<i64, Reading>,
    settings: &Settings,
) -> Option<Decision> {
    if !settings.auto_switch {
        return None;
    }
    let from = accounts.iter().find(|a| Some(a.num) == active)?;
    let used = readings.get(&from.num)?.binding_pct()?;
    if used < settings.threshold {
        return None;
    }
    let left = |a: &Account| {
        readings
            .get(&a.num)
            .and_then(Reading::binding_pct)
            .map(|p| 100.0 - p)
    };
    let best = accounts
        .iter()
        .filter(|a| a.num != from.num && a.signed_in && a.credential == Kind::ChatGpt)
        .filter_map(|a| left(a).map(|l| (a, l)))
        .filter(|(_, l)| *l > 100.0 - used && 100.0 - *l < settings.threshold)
        .max_by(|x, y| x.1.total_cmp(&y.1).then(y.0.num.cmp(&x.0.num)))
        .map(|(a, _)| a);
    let to = best.or_else(|| {
        settings
            .api_keys_as_overflow
            .then(|| {
                accounts
                    .iter()
                    .find(|a| a.num != from.num && a.credential == Kind::ApiKey)
            })
            .flatten()
    })?;
    Some(Decision {
        from: from.clone(),
        to: to.clone(),
        used_pct: used,
    })
}

/// Apply the policy: decide, and switch when it says so.
pub fn check(
    store: &CodexStore,
    readings: &BTreeMap<i64, Reading>,
    now: i64,
) -> Result<Option<(Decision, Switched)>> {
    let settings = store.settings()?;
    let (accounts, active) = store.list()?;
    let Some(decision) = decide(&accounts, active, readings, &settings) else {
        return Ok(None);
    };
    let done = switch::switch(store, &decision.to.num.to_string(), now)?;
    Ok(Some((decision, done)))
}

/// The message for an automatic switch.
pub fn message(d: &Decision) -> String {
    format!(
        "Codex auto-switch: {} is at {:.0}%, switched to {}. Sessions already running stay on {} \
         until restarted; new sessions use {}.",
        d.from.name(),
        d.used_pct,
        d.to.name(),
        d.from.name(),
        d.to.name()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::codex::limits::{Source, Window};

    fn account(num: i64, kind: Kind, signed_in: bool) -> Account {
        Account {
            num,
            alias: None,
            credential: kind,
            email: Some(format!("{num}@x.com")),
            plan: None,
            account_id: None,
            user_id: None,
            key_hint: None,
            key_fingerprint: None,
            signed_in,
            rev: 1,
            added_at: 0,
        }
    }

    fn reading(pct: f64) -> Reading {
        Reading {
            five_hour: Some(Window {
                used_pct: pct,
                window_s: Some(18_000),
                resets_at: None,
            }),
            seven_day: None,
            plan: None,
            source: Source::Api,
            read_at: 0,
        }
    }

    fn on() -> Settings {
        Settings {
            auto_switch: true,
            ..Settings::default()
        }
    }

    #[test]
    fn switches_to_the_account_with_most_left() {
        let accounts = vec![
            account(1, Kind::ChatGpt, true),
            account(2, Kind::ChatGpt, true),
            account(3, Kind::ChatGpt, true),
            account(4, Kind::ChatGpt, false),
        ];
        let readings = BTreeMap::from([
            (1, reading(97.0)),
            (2, reading(40.0)),
            (3, reading(10.0)),
            (4, reading(0.0)),
        ]);
        let d = decide(&accounts, Some(1), &readings, &on()).unwrap();
        assert_eq!((d.from.num, d.to.num), (1, 3));
        assert!(message(&d).contains("new sessions use"));
    }

    #[test]
    fn stays_when_off_below_threshold_or_nothing_better() {
        let accounts = vec![
            account(1, Kind::ChatGpt, true),
            account(2, Kind::ChatGpt, true),
        ];
        let hot = BTreeMap::from([(1, reading(97.0)), (2, reading(10.0))]);
        assert_eq!(decide(&accounts, Some(1), &hot, &Settings::default()), None);
        let cool = BTreeMap::from([(1, reading(50.0)), (2, reading(10.0))]);
        assert_eq!(decide(&accounts, Some(1), &cool, &on()), None);
        let both = BTreeMap::from([(1, reading(97.0)), (2, reading(99.0))]);
        assert_eq!(decide(&accounts, Some(1), &both, &on()), None);
        let unknown = BTreeMap::from([(1, reading(97.0))]);
        assert_eq!(decide(&accounts, Some(1), &unknown, &on()), None);
    }

    #[test]
    fn api_keys_only_as_opt_in_overflow() {
        let accounts = vec![
            account(1, Kind::ChatGpt, true),
            account(2, Kind::ApiKey, true),
        ];
        let readings = BTreeMap::from([(1, reading(100.0))]);
        assert_eq!(decide(&accounts, Some(1), &readings, &on()), None);
        let overflow = Settings {
            api_keys_as_overflow: true,
            ..on()
        };
        let d = decide(&accounts, Some(1), &readings, &overflow).unwrap();
        assert_eq!(d.to.num, 2);
    }
}
