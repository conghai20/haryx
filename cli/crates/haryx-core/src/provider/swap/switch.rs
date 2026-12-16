//! Switching a tool's live sign-in: lock, check the app, capture back, swap, verify, reopen, log.
//!
//! A tool rewrites its live sign-in when it refreshes (Grok rotates its refresh token), so the
//! live value may be newer than the slot's sealed copy. Every switch first keeps the live sign-in
//! in its own slot ("capture back"), and a sign-in HaryX does not know becomes a new slot rather
//! than being overwritten. A failed swap puts the old live value back.

use std::path::PathBuf;

use super::app::AppControl;
use super::store::{Account, Saved, SwapStore};
use super::tool::{AppInfo, Secret, Tool};
use crate::error::{Error, Result};
use crate::fsutil;

/// What capture back did with the live sign-in before it was replaced.
#[derive(Debug, PartialEq)]
pub enum Capture {
    /// No live sign-in.
    Nothing,
    /// The live sign-in matched its slot's sealed copy.
    Unchanged(i64),
    /// The live sign-in was newer (a refresh) and was kept in slot `num`.
    Kept(i64),
    /// An account HaryX didn't know, saved as a new slot so it isn't lost.
    SavedNew(Account),
    /// A sign-in HaryX can't read: its exact text was copied to this file (0600) first.
    BackedUp(PathBuf),
}

/// What [`switch`] did.
#[derive(Debug)]
pub struct Switched {
    pub account: Account,
    pub previous: Option<i64>,
    pub capture: Capture,
    /// The app was quit for the switch and started again (`--reopen`).
    pub reopened: Option<AppInfo>,
    /// Running CLI sessions: they keep the old account until restarted.
    pub running_cli: Vec<u32>,
}

/// Switch options: `--reopen`, and the clock.
#[derive(Clone, Copy, Debug)]
pub struct SwitchOptions {
    pub reopen: bool,
    pub now: i64,
}

/// The tool, its slots and the machine's apps, as the swap flow uses them.
#[derive(Clone, Copy)]
pub struct Swap<'a> {
    pub store: &'a SwapStore,
    pub tool: &'a dyn Tool,
    pub apps: &'a dyn AppControl,
}

/// Make slot `target` (number or alias) the tool's live sign-in.
pub fn switch(swap: Swap<'_>, target: &str, opts: SwitchOptions) -> Result<Switched> {
    let account = swap.store.find(target)?;
    let _lock = swap.store.switch_lock()?;
    let quit = close_app(swap, opts.reopen)?;
    let result = swap_in(swap, &account, opts.now);
    let reopened = match (&quit, &result) {
        (Some(app), _) => reopen(swap.apps, app),
        _ => None,
    };
    let (capture, previous) = result?;
    Ok(Switched {
        account: swap.store.find(&account.num.to_string())?,
        previous,
        capture,
        reopened,
        running_cli: swap.apps.pids(swap.tool.cli_processes()),
    })
}

/// The `appRunning` check: the app's pids when it is open. With `reopen` it is quit instead, and
/// returned so it can be started again.
pub fn close_app(swap: Swap<'_>, reopen: bool) -> Result<Option<AppInfo>> {
    let Some(app) = swap.tool.app() else {
        return Ok(None);
    };
    let pids = swap.apps.pids(app.processes);
    if pids.is_empty() {
        return Ok(None);
    }
    if !reopen {
        return Err(Error::AppRunning {
            app: app.name.to_owned(),
            pids,
        });
    }
    swap.apps.quit(&app, &pids)?;
    Ok(Some(app))
}

fn reopen(apps: &dyn AppControl, app: &AppInfo) -> Option<AppInfo> {
    match apps.open(app) {
        Ok(()) => Some(app.clone()),
        Err(e) => {
            log::warn!("could not reopen {}: {e}", app.name);
            None
        }
    }
}

/// Capture back, write the slot's sign-in, check it took, and record the switch.
fn swap_in(swap: Swap<'_>, account: &Account, now: i64) -> Result<(Capture, Option<i64>)> {
    let (store, tool) = (swap.store, swap.tool);
    let previous = store.list()?.1;
    tool.before_capture();
    let live = tool.read_live()?;
    // A newer synced copy waiting for the tool to close is already in its slot: the live value
    // is the older one, so it is not captured back over it.
    let capture = match (super::synced::take_pending(swap, previous)?, previous) {
        (true, Some(num)) => Capture::Unchanged(num),
        _ => capture(swap, live.as_ref(), now)?,
    };
    let secret = store.sealed(account)?;
    let installed = install(tool, &secret, &account.identity)
        .and_then(|()| store.set_active(Some(account.num)));
    if let Err(e) = installed {
        return Err(undo(tool, live.as_ref(), e));
    }
    // The switch has happened; a history line that could not be written does not undo it.
    if let Err(e) = store.log_switch(now, account.num) {
        log::warn!("could not record the switch in the history: {e}");
    }
    Ok((capture, previous))
}

/// Write `secret` live and read it back: a store that silently kept another value fails here.
fn install(tool: &dyn Tool, secret: &Secret, identity_key: &str) -> Result<()> {
    tool.write_live(secret)?;
    let now_live = tool.read_live()?;
    let took = now_live
        .as_ref()
        .and_then(|s| tool.identity(s).ok())
        .is_some_and(|id| id.key == identity_key);
    if took {
        Ok(())
    } else {
        Err(Error::Switch(format!(
            "{} did not take the new sign-in",
            tool.provider().label()
        )))
    }
}

/// Put the old live value back after a failed swap.
pub(crate) fn restore(tool: &dyn Tool, live: Option<&Secret>) -> Result<()> {
    match live {
        Some(secret) => tool.write_live(secret),
        None => tool.clear_live(),
    }
}

/// Put the old live value back after `failure`, and return the error to show: `failure` itself,
/// or [`Error::LiveMixed`] when the old value could not be put back either.
pub(crate) fn undo(tool: &dyn Tool, live: Option<&Secret>, failure: Error) -> Error {
    match restore(tool, live) {
        Ok(()) => failure,
        Err(put_back) => mixed(tool, &failure, &put_back),
    }
}

/// The live sign-in may hold part of each account. Neither error carries a token (adapters'
/// errors name files and stores, never values).
pub(crate) fn mixed(tool: &dyn Tool, failure: &Error, put_back: &Error) -> Error {
    let label = tool.provider().label();
    let id = tool.provider().name();
    Error::LiveMixed(format!(
        "{failure}. HaryX could not put the previous {label} sign-in back either ({put_back}), \
         so the live {label} sign-in may be mixed: quit {label}, then run \
         `haryx ai --provider {id} switch NUM|ALIAS` to install a saved account, or sign in \
         again in {label}."
    ))
}

/// Keep the live sign-in in its slot before it is replaced (see the module docs).
pub fn capture(swap: Swap<'_>, live: Option<&Secret>, now: i64) -> Result<Capture> {
    let Some(secret) = live else {
        return Ok(Capture::Nothing);
    };
    let Ok(identity) = swap.tool.identity(secret) else {
        return back_up(swap.store, secret, now).map(Capture::BackedUp);
    };
    match swap.store.find_identity(&identity.key)? {
        Some(slot) => Ok(if swap.store.capture(slot.num, secret, &identity)? {
            Capture::Kept(slot.num)
        } else {
            Capture::Unchanged(slot.num)
        }),
        None => match swap.store.save(secret, &identity, None, None, now)? {
            (account, Saved::Added) => Ok(Capture::SavedNew(account)),
            (account, Saved::Updated) => Ok(Capture::Kept(account.num)),
        },
    }
}

/// Copy a live sign-in HaryX can't read to `<store>/backup/live-<unix seconds>`, owner read/write
/// only. Never overwrites an earlier backup.
fn back_up(store: &SwapStore, secret: &Secret, now: i64) -> Result<PathBuf> {
    let dir = store.root().join("backup");
    std::fs::create_dir_all(&dir)?;
    let mut path = dir.join(format!("live-{now}"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("live-{now}-{n}"));
        n += 1;
    }
    fsutil::atomic_write_text(&path, secret.expose(), fsutil::WriteOptions::default())?;
    Ok(path)
}

/// After a tool has started on its new sign-in: when the live value is the active slot's, keep it
/// in the slot (capture back) and drop the previous value the live store kept.
pub fn settle(swap: Swap<'_>) -> Result<()> {
    if super::synced::settle_pending(swap)? {
        return Ok(());
    }
    let Some(live) = swap.tool.read_live()? else {
        return Ok(());
    };
    let (accounts, active) = swap.store.list()?;
    // A sign-in a slot already holds needs no identity (a network call for some tools, run on
    // every background refresh): the slot's registry entry already says whose it is.
    let holder = accounts
        .iter()
        .filter(|a| a.signed_in)
        .find(|a| swap.store.sealed(a).is_ok_and(|sealed| sealed == live));
    if let Some(slot) = holder {
        if active == Some(slot.num) {
            swap.tool.forget_previous()?;
        }
        return Ok(());
    }
    let Ok(identity) = swap.tool.identity(&live) else {
        return Ok(());
    };
    let Some(slot) = swap.store.find_identity(&identity.key)? else {
        return Ok(());
    };
    if active == Some(slot.num) {
        swap.store.capture(slot.num, &live, &identity)?;
        swap.tool.forget_previous()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
