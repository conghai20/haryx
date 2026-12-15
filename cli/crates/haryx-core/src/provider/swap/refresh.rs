//! Refreshing a parked slot's sign-in before HaryX uses it (usage readings, auto-switch), for
//! tools whose refresh tokens rotate (Grok OAuth).
//!
//! A refresh revokes the refresh token it used, so it runs only under the switch lock (a switch
//! cannot install the old copy meanwhile), only on the machine holding the slot's refresh lease
//! ([`crate::provider::lease`]), never on the active slot (the tool refreshes that one itself), and
//! the rotated sign-in is sealed before it is returned.

use std::time::Duration;

use super::store::{Account, SwapStore};
use super::tool::{Secret, Tool};
use crate::provider::lease;

/// How often sealing a rotated sign-in is tried before the refresh reports failure.
const SEAL_ATTEMPTS: u32 = 3;
const SEAL_RETRY_DELAY: Duration = Duration::from_millis(200);

/// Why a refresh failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshError {
    /// The refresh token was spent or refused (`invalid_grant`, 401): sign in again.
    Spent(String),
    /// Try again later.
    Transient(String),
}

impl std::fmt::Display for RefreshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RefreshError::Spent(m) | RefreshError::Transient(m) => f.write_str(m),
        }
    }
}

fn transient(e: impl std::fmt::Display) -> RefreshError {
    RefreshError::Transient(e.to_string())
}

/// The slot's sign-in, refreshed first when the tool says it is near expiry and this machine may
/// refresh it. A spent refresh token marks the slot signed out, unless a newer copy turned up in
/// the slot or the live file meanwhile.
pub fn fresh_sign_in(
    store: &SwapStore,
    tool: &dyn Tool,
    account: &Account,
    now: i64,
) -> Result<Secret, RefreshError> {
    let sealed = store.sealed(account).map_err(transient)?;
    if !tool.needs_refresh(&sealed, now) {
        return Ok(sealed);
    }
    let _lock = store.switch_lock().map_err(transient)?;
    let (accounts, active) = store.list().map_err(transient)?;
    let account = accounts
        .into_iter()
        .find(|a| a.num == account.num)
        .ok_or_else(|| transient(format!("account #{} is gone", account.num)))?;
    let sealed = store.sealed(&account).map_err(transient)?;
    if !account.signed_in {
        return Err(RefreshError::Spent(format!(
            "{} account #{} is signed out; sign in again",
            tool.provider().label(),
            account.num
        )));
    }
    if active == Some(account.num) || !tool.needs_refresh(&sealed, now) {
        return Ok(sealed);
    }
    if !lease::may_refresh(store, &account, now) {
        return Err(RefreshError::Transient(
            "another of your machines refreshes this account; its sync brings the new sign-in"
                .into(),
        ));
    }
    match tool.refresh(&sealed, now) {
        Ok(rotated) => {
            seal(store, tool, &account, &rotated)?;
            Ok(rotated)
        }
        Err(RefreshError::Spent(why)) => match newer_copy(store, tool, &account, &sealed) {
            Some(newer) => Ok(newer),
            None => {
                if let Err(e) = store.set_signed_in(account.num, false) {
                    log::warn!("could not mark account #{} signed out: {e}", account.num);
                }
                Err(RefreshError::Spent(why))
            }
        },
        Err(e) => Err(e),
    }
}

/// A copy written while the request ran (sync into the slot, or the tool signed in as this
/// account in the live file) is not the spent one.
fn newer_copy(
    store: &SwapStore,
    tool: &dyn Tool,
    account: &Account,
    spent: &Secret,
) -> Option<Secret> {
    if let Ok(slot) = store.sealed(account)
        && &slot != spent
    {
        return Some(slot);
    }
    let live = tool.read_live().ok().flatten()?;
    let identity = tool.identity(&live).ok()?;
    if identity.key != account.identity || &live == spent {
        return None;
    }
    store.capture(account.num, &live, &identity).ok()?;
    Some(live)
}

/// Seal the rotated sign-in, retrying: the old refresh token is already revoked.
fn seal(
    store: &SwapStore,
    tool: &dyn Tool,
    account: &Account,
    rotated: &Secret,
) -> Result<(), RefreshError> {
    let identity = tool.identity(rotated).map_err(transient)?;
    let mut last = String::new();
    for attempt in 0..SEAL_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(SEAL_RETRY_DELAY);
        }
        match store.capture(account.num, rotated, &identity) {
            Ok(_) => return Ok(()),
            Err(e) => last = e.to_string(),
        }
    }
    log::error!(
        "account #{} was refreshed but its new sign-in could not be saved: {last}",
        account.num
    );
    Err(RefreshError::Transient(format!(
        "account #{} was refreshed but its new sign-in could not be saved ({last}); \
         if it shows signed out, sign in again",
        account.num
    )))
}
