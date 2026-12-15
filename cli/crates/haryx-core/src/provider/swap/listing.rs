//! `haryx ai --provider <id> list --json` for the swap providers (contracts:
//! `packages/contracts/haryx/accounts-{grok,copilot,zed}.json`). Never carries a token.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::autoswitch::Settings;
use super::store::{Account, SwapStore};
use super::tool::{Tool, Usage};
use super::usage::usage_json;
use crate::provider::Provider;

/// What `list --json` shows besides the registry: the active slot, the surfaces that follow it,
/// the usage read per slot (`Err` is the reading's error, in words, never a token) and, for the
/// tools with auto-switch (Grok, Copilot), its settings.
pub struct ListView<'a> {
    pub provider: Provider,
    pub active: Option<i64>,
    pub follows: &'a [&'a str],
    pub usage: &'a UsageBySlot,
    pub auto: Option<Settings>,
}

/// One account in the contract's shape.
pub fn account_json(a: &Account, view: &ListView<'_>) -> Value {
    let is_active = Some(a.num) == view.active;
    let reading = view.usage.get(&a.num);
    let usage = match reading {
        Some(Ok(u)) => usage_json(u),
        _ => Value::Null,
    };
    let plan = match reading {
        Some(Ok(u)) if u.plan.is_some() => u.plan.clone(),
        _ => a.plan.clone(),
    };
    json!({
        "num": a.num,
        "alias": a.alias,
        "active": is_active,
        "provider": view.provider.name(),
        "credential": a.credential,
        "email": a.email,
        "plan": plan,
        "keyHint": a.key_hint,
        "signedIn": a.signed_in,
        "follows": if is_active { view.follows.to_vec() } else { Vec::new() },
        "usage": usage,
        "usageError": match reading {
            Some(Err(e)) => json!(e),
            _ => Value::Null,
        },
    })
}

/// Each signed-in slot's usage, read from its sealed sign-in. A tool without usage (Zed) gives an
/// empty map. Errors are kept per slot, in words.
pub fn read_usage(store: &SwapStore, tool: &dyn Tool, accounts: &[Account]) -> UsageBySlot {
    let now = jiff::Timestamp::now().as_second();
    accounts
        .iter()
        .filter(|a| a.signed_in)
        .filter_map(|a| {
            // A parked sign-in near expiry is refreshed (and sealed) first.
            let reading = super::refresh::fresh_sign_in(store, tool, a, now)
                .map_err(|e| e.to_string())
                .and_then(|secret| tool.usage(&secret).map_err(|e| e.to_string()));
            match reading {
                Ok(None) => None,
                Ok(Some(u)) => Some((a.num, Ok(u))),
                Err(e) => Some((a.num, Err(e))),
            }
        })
        .collect()
}

/// Usage per slot number.
pub type UsageBySlot = BTreeMap<i64, Result<Usage, String>>;

/// The whole `list --json` envelope. `autoSwitch` and `threshold` only where auto-switch applies.
pub fn list_json(accounts: &[Account], view: &ListView<'_>) -> Value {
    let mut out = json!({
        "schemaVersion": 1,
        "provider": view.provider.name(),
        "active": view.active,
        "accounts": accounts.iter().map(|a| account_json(a, view)).collect::<Vec<_>>(),
    });
    if let (Some(auto), Some(obj)) = (&view.auto, out.as_object_mut()) {
        obj.insert("autoSwitch".into(), json!(auto.auto_switch));
        obj.insert("threshold".into(), json!(auto.threshold));
    }
    out
}

#[cfg(test)]
pub(crate) mod tests;
