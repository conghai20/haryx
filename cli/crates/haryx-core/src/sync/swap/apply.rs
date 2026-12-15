//! Taking a merged row here (`sync/swap.rs`).

use serde_json::Value;

use super::{SwapSide, swap_rows};
use crate::provider::swap::store::Synced;
use crate::provider::swap::{Account, Credential, Identity, Secret, SwapStore, synced};
use crate::sync::merge::Values;
use crate::sync::{Skipped, SyncError};

/// The sign-in a merged row carries, or why it cannot be taken.
fn synced_from(wanted: &Values) -> Result<Synced, String> {
    let text = |f: &str| {
        wanted
            .get(f)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let token = text("token").ok_or("the synced sign-in had no value")?;
    let key = text("identity").ok_or("the synced sign-in does not say whose it is")?;
    let credential = match text("credential").as_deref() {
        Some("oauth") => Credential::Oauth,
        Some("api_key") => Credential::ApiKey,
        other => return Err(format!("'{}' needs a newer HaryX", other.unwrap_or(""))),
    };
    Ok(Synced {
        secret: Secret::new(token),
        identity: Identity {
            key,
            email: text("email"),
            plan: text("plan"),
            credential,
            key_hint: text("keyHint"),
        },
        rev: wanted.get("rev").and_then(Value::as_u64).unwrap_or(0),
        signed_in: wanted
            .get("signedIn")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    })
}

/// Take a merged row here: its sign-in when it differs (never over a later refresh sealed here),
/// its alias, and the live tool when the slot is active here.
pub(super) fn apply(
    side: &SwapSide,
    num: Option<i64>,
    wanted: &Values,
    now: i64,
) -> Result<Skipped, SyncError> {
    let local_err = |e: crate::Error| SyncError::Local(e.to_string());
    let synced = match synced_from(wanted) {
        Ok(s) => s,
        Err(why) => return Ok(vec![("token".into(), why)]),
    };
    let store = &side.store;
    let (accounts, active) = store.list().map_err(local_err)?;
    let here = num.and_then(|n| accounts.into_iter().find(|a| a.num == n));
    let sealed = here.as_ref().and_then(|a| store.sealed(a).ok());
    let newer_here = sealed.as_ref().is_some_and(|s| {
        let ours = side.tool.expires_at(s);
        side.tool.rotates(s) && ours > swap_rows::expires_at(wanted) && ours.is_some()
    });
    let changed = !newer_here
        && match &here {
            Some(a) => {
                a.rev != synced.rev
                    || a.signed_in != synced.signed_in
                    || sealed.as_ref() != Some(&synced.secret)
            }
            None => true,
        };
    let account = match (changed, here) {
        (false, Some(a)) => a,
        _ => match store.take_synced(&synced, now) {
            Ok(account) => account,
            Err(e @ crate::Error::Lock(_)) => return Err(local_err(e)),
            Err(e) => return Ok(vec![("account".into(), format!("not taken here: {e}"))]),
        },
    };
    let skipped = apply_alias(store, &account, wanted)?;
    if changed && synced.signed_in && active == Some(account.num) {
        match synced::install(side.swap(), account.num) {
            Ok(true) => {}
            Ok(false) => log::info!(
                "{} is running; the synced sign-in goes live once it closes",
                store.provider().label()
            ),
            Err(e) => log::warn!(
                "could not update the live {} sign-in: {e}",
                store.provider().label()
            ),
        }
    }
    Ok(skipped)
}

fn apply_alias(
    store: &SwapStore,
    account: &Account,
    wanted: &Values,
) -> Result<Skipped, SyncError> {
    let alias = wanted
        .get("alias")
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty());
    if account.alias.as_deref() == alias {
        return Ok(Skipped::new());
    }
    match store.set_alias(&account.num.to_string(), alias) {
        Ok(_) => Ok(Skipped::new()),
        Err(crate::Error::Validation(_)) => Ok(vec![(
            "alias".to_owned(),
            format!(
                "another {} account here has that name",
                store.provider().label()
            ),
        )]),
        Err(e) => Err(SyncError::Local(e.to_string())),
    }
}
