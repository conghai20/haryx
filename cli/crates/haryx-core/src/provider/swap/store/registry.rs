//! The registry file's shape and the lookups on it (no secrets: `accounts.json`).

use serde::{Deserialize, Serialize};

use super::Account;
use crate::error::{Error, Result};
use crate::provider::Provider;
use crate::provider::swap::autoswitch::Settings;
use crate::provider::swap::tool::Identity;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Registry {
    #[serde(default)]
    pub active: Option<i64>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub settings: Settings,
}

pub(super) fn new_account(num: i64, identity: &Identity, now: i64) -> Account {
    Account {
        num,
        alias: None,
        identity: identity.key.clone(),
        email: None,
        plan: None,
        credential: identity.credential,
        key_hint: None,
        rev: 0,
        signed_in: true,
        added_at: now,
    }
}

pub(super) fn apply_identity(account: &mut Account, identity: &Identity) {
    account.email = identity.email.clone();
    account.credential = identity.credential;
    account.key_hint = identity.key_hint.clone();
    if identity.plan.is_some() {
        account.plan = identity.plan.clone();
    }
}

pub(super) fn find<'a>(reg: &'a Registry, target: &str, provider: Provider) -> Result<&'a Account> {
    let target = target.trim();
    let by_num = target.parse::<i64>().ok();
    reg.accounts
        .iter()
        .find(|a| Some(a.num) == by_num)
        .or_else(|| {
            reg.accounts.iter().find(|a| {
                a.alias
                    .as_deref()
                    .is_some_and(|alias| alias.eq_ignore_ascii_case(target))
            })
        })
        .ok_or_else(|| {
            Error::AccountNotFound(format!("no {} account '{target}'", provider.label()))
        })
}

pub(super) fn ensure_alias_free(reg: &Registry, alias: &str, except: Option<i64>) -> Result<()> {
    let taken = reg.accounts.iter().any(|a| {
        Some(a.num) != except
            && a.alias
                .as_deref()
                .is_some_and(|other| other.eq_ignore_ascii_case(alias))
    });
    if taken {
        return Err(Error::Validation(format!(
            "the alias '{alias}' is already used"
        )));
    }
    Ok(())
}
