//! Deciding what each target should carry, and pushing it through [`super::forge::push`].

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::pick::{Candidate, choose};
use super::store::{CiStore, Pushed, Target};
use crate::credentials::looks_like_api_key;
use crate::error::Result;
use crate::models::get_timestamp;
use crate::oauth::account_headroom;
use crate::settings::load_settings;
use crate::switcher::{Switcher, groups_of, record};
use crate::sync::sources::slot_token;

/// Characters of the SHA-256 kept as a token's fingerprint: enough to tell tokens apart, too few to
/// be of use to anyone reading `ci.json`.
const FINGERPRINT_LEN: usize = 12;

/// A setup-token or API-key account on this machine.
#[derive(Clone, Debug, PartialEq)]
pub struct TokenAccount {
    pub num: String,
    pub email: String,
    pub token: String,
    pub is_api_key: bool,
    pub disabled: bool,
    pub groups: Vec<String>,
    /// Percent left in the binding window; `None` when unread (API keys have no reading).
    pub headroom: Option<f64>,
    /// The account's switch-away point in percent used (its own, else the global default).
    pub threshold: f64,
}

/// What a sync does to one target.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Write this account's token to the secret.
    Push { email: String, token: String },
    /// The secret already holds the right token.
    Keep { email: String },
    /// Nothing can be pushed: why.
    Fail(String),
}

/// The result of a sync for one target, as `--json` prints it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Outcome {
    pub target: String,
    /// `pushed`, `unchanged`, `would-push` (dry run) or `failed`.
    pub result: &'static str,
    pub account: Option<String>,
    /// The account carried before this sync, when a push changed it.
    pub previous: Option<String>,
    pub error: Option<String>,
}

/// Writes `token` to `target`'s secret; the error is shown to the user as is.
pub type PushFn<'a> = &'a dyn Fn(&Target, &str) -> std::result::Result<(), String>;

/// A short, one-way fingerprint of a token.
pub fn fingerprint(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        .chars()
        .take(FINGERPRINT_LEN)
        .collect()
}

/// Every setup-token and API-key account, in rotation order. Usage comes from the usage store, as
/// `haryx ai list` reads it.
pub fn token_accounts(switcher: &Switcher) -> Result<Vec<TokenAccount>> {
    let data = switcher.sequence_or_empty()?;
    let default_threshold = load_settings(switcher.backup_dir()).threshold;
    let usage = switcher.usage_by_account();
    let accounts = switcher
        .account_policies()?
        .into_iter()
        .filter_map(|(num, policy)| {
            let rec = record(&data, &num)?;
            let email = rec.get("email").and_then(Value::as_str)?.to_owned();
            let token = slot_token(switcher, &num, &email)?;
            let reading = usage.get(&num).and_then(Option::as_ref);
            Some(TokenAccount {
                is_api_key: looks_like_api_key(Some(&token)),
                disabled: Switcher::disabled_from_data(&data, &num),
                groups: groups_of(rec),
                headroom: headroom_of(reading),
                threshold: policy.threshold.unwrap_or(default_threshold),
                num,
                email,
                token,
            })
        })
        .collect();
    Ok(accounts)
}

/// Headroom from a stored reading. A sentinel (expired token, sign in again, ...) counts as none
/// left, so a broken token is never chosen over a working one.
fn headroom_of(reading: Option<&Value>) -> Option<f64> {
    match reading {
        Some(Value::String(_)) => Some(0.0),
        other => account_headroom(other, &[]),
    }
}

fn in_group(account: &TokenAccount, group: Option<&str>) -> bool {
    group.is_none_or(|g| account.groups.iter().any(|a| a.eq_ignore_ascii_case(g)))
}

/// What `target` should carry now.
pub fn plan_target(target: &Target, accounts: &[TokenAccount]) -> Action {
    let chosen = match &target.account {
        Some(email) => match accounts
            .iter()
            .find(|a| a.email.eq_ignore_ascii_case(email))
        {
            Some(account) if account.disabled => {
                return Action::Fail(format!(
                    "{email} is disabled: 'haryx ai enable' it, or pin another account"
                ));
            }
            Some(account) => account,
            None => {
                return Action::Fail(format!(
                    "{email} is not a setup-token or API-key account on this machine"
                ));
            }
        },
        None => {
            let pool: Vec<&TokenAccount> = accounts
                .iter()
                .filter(|a| !a.is_api_key && !a.disabled && in_group(a, target.group.as_deref()))
                .collect();
            let candidates: Vec<Candidate> = pool
                .iter()
                .map(|a| Candidate {
                    email: a.email.clone(),
                    headroom: a.headroom,
                    floor: 100.0 - a.threshold,
                })
                .collect();
            let current = target.pushed.as_ref().map(|p| p.email.as_str());
            match choose(&candidates, current)
                .and_then(|c| pool.iter().copied().find(|a| a.email == c.email))
            {
                Some(account) => account,
                None => {
                    return Action::Fail(match &target.group {
                        Some(g) => format!("group '{g}' has no enabled setup-token account"),
                        None => "there is no enabled setup-token account to choose from".into(),
                    });
                }
            }
        }
    };
    let up_to_date = target.pushed.as_ref().is_some_and(|p| {
        p.email.eq_ignore_ascii_case(&chosen.email) && p.fingerprint == fingerprint(&chosen.token)
    });
    if up_to_date {
        Action::Keep {
            email: chosen.email.clone(),
        }
    } else {
        Action::Push {
            email: chosen.email.clone(),
            token: chosen.token.clone(),
        }
    }
}

/// Bring every target (or the one `only` names) up to date. `force` pushes even an up-to-date
/// target; `dry_run` reports what would be pushed and changes nothing. `load` reads the token
/// accounts under the CI lock, so a sync that waited on another never pushes a token that changed
/// meanwhile.
pub fn sync(
    store: &CiStore,
    load: &dyn Fn() -> Result<Vec<TokenAccount>>,
    push: PushFn<'_>,
    only: Option<&str>,
    force: bool,
    dry_run: bool,
) -> Result<Vec<Outcome>> {
    store.update(|targets| {
        let accounts = load()?;
        let accounts = accounts.as_slice();
        let mut outcomes = Vec::new();
        let updated = targets
            .into_iter()
            .map(|target| {
                if only.is_some_and(|id| !target.matches(id)) {
                    return target;
                }
                let (next, outcome) = sync_one(target, accounts, push, force, dry_run);
                outcomes.push(outcome);
                next
            })
            .collect();
        Ok((updated, outcomes))
    })
}

fn sync_one(
    target: Target,
    accounts: &[TokenAccount],
    push: PushFn<'_>,
    force: bool,
    dry_run: bool,
) -> (Target, Outcome) {
    let previous = target.pushed.as_ref().map(|p| p.email.clone());
    let outcome = |result, account: Option<String>, error| Outcome {
        target: target.id(),
        result,
        previous: previous
            .clone()
            .filter(|p| result == "pushed" && account.as_ref().is_some_and(|a| a != p)),
        account,
        error,
    };
    let (email, token) = match plan_target(&target, accounts) {
        Action::Fail(why) => {
            let out = outcome("failed", None, Some(why.clone()));
            let next = if dry_run {
                target.clone()
            } else {
                Target {
                    last_error: Some(why),
                    ..target.clone()
                }
            };
            return (next, out);
        }
        Action::Keep { email } if !force => {
            let out = outcome("unchanged", Some(email), None);
            let next = if dry_run {
                target.clone()
            } else {
                Target {
                    last_error: None,
                    ..target.clone()
                }
            };
            return (next, out);
        }
        Action::Keep { email } => {
            let token = accounts
                .iter()
                .find(|a| a.email == email)
                .map(|a| a.token.clone())
                .unwrap_or_default();
            (email, token)
        }
        Action::Push { email, token } => (email, token),
    };
    if dry_run {
        let out = outcome("would-push", Some(email), None);
        return (target.clone(), out);
    }
    match push(&target, &token) {
        Ok(()) => {
            let out = outcome("pushed", Some(email.clone()), None);
            let next = Target {
                pushed: Some(Pushed {
                    fingerprint: fingerprint(&token),
                    email,
                    at: get_timestamp(),
                }),
                last_error: None,
                ..target.clone()
            };
            (next, out)
        }
        Err(why) => {
            let out = outcome("failed", Some(email), Some(why.clone()));
            let next = Target {
                last_error: Some(why),
                ..target.clone()
            };
            (next, out)
        }
    }
}
