//! Switching the live Codex sign-in, and repairing it when a running Codex writes another account
//! back.
//!
//! A running Codex keeps its sign-in in memory and, when it refreshes, writes the new tokens back to
//! the live store. So the live sign-in can hold (a) the active slot's newest tokens, (b) another
//! known slot's newest tokens, after a session started before a switch refreshed, or (c) an
//! account HaryX doesn't know. Each sweep keeps the newest tokens in their own slot and never
//! drops a sign-in it can't put back.

use std::path::PathBuf;

use super::auth::AuthJson;
use super::store::{Account, CodexStore, Saved};
use crate::{Error, Result, fsutil};

/// What [`switch`] did.
#[derive(Debug)]
pub struct Switched {
    pub account: Account,
    /// The account active before, when another.
    pub previous: Option<Account>,
    /// The live sign-in, captured before it was replaced.
    pub captured: Capture,
}

/// What happened to the live sign-in before it was replaced.
#[derive(Debug, PartialEq)]
pub enum Capture {
    /// Nothing was signed in.
    Empty,
    /// It matched its slot, which was kept or updated with its newer tokens.
    Kept { num: i64, updated: bool },
    /// An account HaryX didn't know: saved as a new slot so it isn't lost.
    SavedNew(Account),
    /// A sign-in HaryX can't keep in a slot (unreadable, or another auth mode): its exact text was
    /// copied here before it was replaced.
    BackedUp(PathBuf),
}

/// What [`repair`] found.
#[derive(Debug, PartialEq)]
pub enum Repair {
    /// The live sign-in is the active slot's (its newer tokens kept, if any).
    Clean,
    /// Nothing to compare: no active slot and no known live sign-in, or nothing signed in.
    Idle,
    /// No slot was active; the live sign-in is a known slot's, now marked active.
    Adopted(Account),
    /// A running session signed back in as `intruder`; its tokens went to its slot and the active
    /// slot's sign-in was put back.
    Reinstalled { intruder: Account, active: Account },
    /// The live sign-in is an account HaryX doesn't know. Left alone.
    Unknown(String),
}

/// Make `target` the live Codex sign-in.
pub fn switch(store: &CodexStore, target: &str, now: i64) -> Result<Switched> {
    let _lock = store.switch_lock()?;
    let live = store.live()?;
    let num = store.resolve(target)?.num;
    // Waits out a refresh of the target in flight, then reads what it sealed.
    let _slot = store.slot_lock(num)?;
    let account = store.resolve(&num.to_string())?;
    let auth = store.sealed(&account)?;
    let (accounts, active) = store.list()?;
    let previous = accounts
        .iter()
        .find(|a| Some(a.num) == active && a.num != account.num)
        .cloned();
    // Codex's own lock, from the read to the write: a refresh in between would be lost.
    let held = live.lock()?;
    let raw = live.read_raw()?;
    let current = match raw.as_deref().map(AuthJson::parse).transpose() {
        Ok(current) => current
            .filter(|a| a.identity().is_ok())
            .map(|a| a.without_other_sessions()),
        Err(Error::Validation(e)) => {
            log::warn!("the live Codex sign-in is unreadable; it is backed up and replaced: {e}");
            None
        }
        Err(e) => return Err(e),
    };
    let captured = match (raw, &current) {
        // Nothing HaryX can put in a slot: keep the exact text before it is overwritten.
        (Some(text), None) => Capture::BackedUp(back_up_live(store, &text, now)?),
        _ => capture(store, current, now)?,
    };
    live.write_locked(&held, &auth)?;
    drop(held);
    store.set_active(Some(account.num))?;
    store.log_switch(now, account.num)?;
    Ok(Switched {
        account,
        previous,
        captured,
    })
}

/// Copy a live sign-in HaryX can't keep to `<codex store>/backup/auth-<unix seconds>.json`, owner
/// read/write only. Never overwrites an earlier backup.
fn back_up_live(store: &CodexStore, text: &str, now: i64) -> Result<PathBuf> {
    let dir = store.root().join("backup");
    std::fs::create_dir_all(&dir)?;
    let path = (0..)
        .map(|n| match n {
            0 => dir.join(format!("auth-{now}.json")),
            n => dir.join(format!("auth-{now}-{n}.json")),
        })
        .find(|p| !p.exists())
        .expect("an unused name");
    fsutil::atomic_write_text(&path, text, fsutil::WriteOptions::default())?;
    Ok(path)
}

/// Keep the live sign-in's tokens in their slot, or save an unknown sign-in as a new slot.
fn capture(store: &CodexStore, live: Option<AuthJson>, now: i64) -> Result<Capture> {
    let Some(live) = live else {
        return Ok(Capture::Empty);
    };
    let Ok(identity) = live.identity() else {
        // A sign-in HaryX can't manage (another auth mode). Replacing it loses nothing HaryX could
        // keep, and Codex itself can't use two sign-ins at once.
        return Ok(Capture::Empty);
    };
    match store.find_identity(&identity)? {
        Some(slot) => {
            let updated = keep_newer(store, &slot, &live)?;
            Ok(Capture::Kept {
                num: slot.num,
                updated,
            })
        }
        None => {
            let (account, saved) = store.save(&live, None, None, now)?;
            debug_assert_eq!(saved, Saved::Added);
            Ok(Capture::SavedNew(account))
        }
    }
}

/// Seal `live` into `slot` only when its tokens are strictly newer than the slot's copy (or the
/// slot has no readable copy). A tie, or ages that can't be compared, keep the sealed copy: it may
/// be a refresh HaryX or another machine made, and the live refresh token the revoked one.
fn keep_newer(store: &CodexStore, slot: &Account, live: &AuthJson) -> Result<bool> {
    let sealed = store.sealed(slot).ok();
    if sealed.as_ref() == Some(live) {
        return Ok(false);
    }
    if sealed.as_ref().is_some_and(|s| !live.is_newer_than(s)) {
        return Ok(false);
    }
    store.store_rotation(slot.num, live)?;
    Ok(true)
}

/// Compare the live sign-in with the active slot and put things right (see [`Repair`]). Run on
/// every `list`, poll and switch.
pub fn repair(store: &CodexStore) -> Result<Repair> {
    let _lock = store.switch_lock()?;
    let live_store = store.live()?;
    // Signed out: nothing to compare, so don't create `auth.lock` (or `~/.codex`) or wait on it.
    if live_store.read_raw()?.is_none() {
        return Ok(Repair::Idle);
    }
    let held = live_store.lock()?;
    let Some(live) = live_store.read()?.map(|a| a.without_other_sessions()) else {
        return Ok(Repair::Idle);
    };
    let Ok(identity) = live.identity() else {
        return Ok(Repair::Idle);
    };
    let (accounts, active) = store.list()?;
    let holder = store.find_identity(&identity)?;
    let active = active.and_then(|n| accounts.into_iter().find(|a| a.num == n));
    match (holder, active) {
        (None, _) => Ok(Repair::Unknown(identity.label())),
        (Some(holder), None) => {
            keep_newer(store, &holder, &live)?;
            store.set_active(Some(holder.num))?;
            Ok(Repair::Adopted(holder))
        }
        (Some(holder), Some(active)) if holder.num == active.num => {
            keep_newer(store, &holder, &live)?;
            Ok(Repair::Clean)
        }
        (Some(intruder), Some(active)) => {
            keep_newer(store, &intruder, &live)?;
            let auth = store.sealed(&active)?;
            live_store.write_locked(&held, &auth)?;
            Ok(Repair::Reinstalled { intruder, active })
        }
    }
}

/// What [`sync_live`] did with the live sign-in of the active slot.
#[derive(Debug, PartialEq, Eq)]
pub enum LiveSync {
    /// Nothing to do: no active slot, the live sign-in is not its, or both copies agree.
    Idle,
    /// The live sign-in had newer tokens: kept in the slot with a bumped `rev`, for sync to publish.
    Captured,
    /// The slot's copy (synced from another machine) was newer: installed as the live sign-in.
    Installed,
    /// The slot's copy is newer but Codex is running; a later sync installs it.
    Waiting,
}

/// Bring the active slot and the live sign-in together for sync: capture newer live tokens, or
/// install a newer synced copy, but only while the live sign-in is still that account's and no
/// `codex` runs (a running Codex would write its older tokens back).
pub fn sync_live(store: &CodexStore, codex_running: bool) -> Result<LiveSync> {
    let _lock = store.switch_lock()?;
    let (accounts, active) = store.list()?;
    let Some(slot) = active.and_then(|n| accounts.into_iter().find(|a| a.num == n)) else {
        return Ok(LiveSync::Idle);
    };
    let live_store = store.live()?;
    if live_store.read_raw()?.is_none() {
        return Ok(LiveSync::Idle);
    }
    let held = live_store.lock()?;
    let Some(live) = live_store.read()?.map(|a| a.without_other_sessions()) else {
        return Ok(LiveSync::Idle);
    };
    let belongs = live
        .identity()
        .is_ok_and(|identity| identity.key() == slot.identity_key());
    let Some(sealed) = store.sealed(&slot).ok().filter(|_| belongs) else {
        return Ok(LiveSync::Idle);
    };
    if sealed == live {
        return Ok(LiveSync::Idle);
    }
    // The sealed copy wins unless the live one is strictly newer.
    if live.is_newer_than(&sealed) {
        store.store_rotation(slot.num, &live)?;
        return Ok(LiveSync::Captured);
    }
    if codex_running {
        return Ok(LiveSync::Waiting);
    }
    live_store.write_locked(&held, &sealed)?;
    Ok(LiveSync::Installed)
}

/// Save the live sign-in as a slot (`add --current`).
pub fn save_current(store: &CodexStore, alias: Option<&str>, now: i64) -> Result<(Account, Saved)> {
    let _lock = store.switch_lock()?;
    let live = store.live()?.read()?.ok_or_else(|| {
        Error::AccountNotFound(format!(
            "Codex is not signed in (nothing in {})",
            store.codex_home().display()
        ))
    })?;
    let (account, saved) = store.save(&live, alias, None, now)?;
    if store.list()?.1.is_none() {
        store.set_active(Some(account.num))?;
    }
    Ok((account, saved))
}

/// Make a just-added `account` the live sign-in when that loses nothing: Codex is signed out, or
/// `account` is already the active slot (its fresh sign-in replaces the tokens it had). Otherwise the
/// live sign-in is left alone and `None` returned. Without this, `codex` in a terminal still asks
/// for a sign-in after one was added in HaryX.
pub fn activate_added(store: &CodexStore, account: &Account, now: i64) -> Result<Option<Switched>> {
    let signed_out = store.live()?.read_raw()?.is_none();
    let is_active = store.list()?.1 == Some(account.num);
    if !signed_out && !is_active {
        return Ok(None);
    }
    switch(store, &account.num.to_string(), now).map(Some)
}

/// The message for a running Codex after a switch.
pub fn running_warning(previous: Option<&Account>, running: &[String]) -> Option<String> {
    if running.is_empty() {
        return None;
    }
    let old = previous.map_or_else(|| "the previous account".to_owned(), Account::name);
    Some(format!(
        "{} running: sessions already running stay on {old} until restarted.",
        running.join(", ")
    ))
}

#[cfg(test)]
mod tests;
