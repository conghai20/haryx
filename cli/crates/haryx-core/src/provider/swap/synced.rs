//! A sign-in that sync brought for the slot that is active here (plan: Sync): it goes into the
//! tool's live store only while the tool is not running. Otherwise it waits, marked in
//! `pending-live` (a slot number, no secret), and until then capture back must not put the older
//! live value over it: [`super::switch::settle`] installs it on the first look with the tool closed,
//! and a switch away drops the mark (the slot already holds the newer copy).

use super::switch::Swap;
use crate::error::Result;

const PENDING: &str = "pending-live";

/// The slot whose synced sign-in still waits to go live, if any.
pub fn pending(swap: Swap<'_>) -> Option<i64> {
    std::fs::read_to_string(swap.store.root().join(PENDING))
        .ok()
        .and_then(|t| t.trim().parse().ok())
}

fn set_pending(swap: Swap<'_>, num: Option<i64>) -> Result<()> {
    let path = swap.store.root().join(PENDING);
    match num {
        Some(num) => {
            std::fs::create_dir_all(swap.store.root())?;
            std::fs::write(path, num.to_string())?;
        }
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        },
    }
    Ok(())
}

/// Whether the tool runs: its app or a CLI session.
fn running(swap: Swap<'_>) -> bool {
    let app = swap
        .tool
        .app()
        .is_some_and(|app| !swap.apps.pids(app.processes).is_empty());
    app || !swap.apps.pids(swap.tool.cli_processes()).is_empty()
}

/// Put slot `num`'s sealed sign-in live now, or mark it to wait while the tool runs. Returns
/// whether it went live. The caller holds the switch lock.
fn install_locked(swap: Swap<'_>, num: i64) -> Result<bool> {
    if running(swap) {
        set_pending(swap, Some(num))?;
        return Ok(false);
    }
    let account = swap.store.find(&num.to_string())?;
    let secret = swap.store.sealed(&account)?;
    swap.tool.write_live(&secret)?;
    swap.tool.forget_previous()?;
    set_pending(swap, None)?;
    Ok(true)
}

/// Sync took a newer sign-in into slot `num`, which is active here: install it, or let it wait.
pub fn install(swap: Swap<'_>, num: i64) -> Result<bool> {
    let _lock = swap.store.switch_lock()?;
    install_locked(swap, num)
}

/// For [`super::switch::settle`]: `true` while the live value must not be captured back, because
/// a newer synced copy waits for the tool to close (it is installed here once it has).
pub fn settle_pending(swap: Swap<'_>) -> Result<bool> {
    let Some(num) = pending(swap) else {
        return Ok(false);
    };
    let _lock = swap.store.switch_lock()?;
    if swap.store.list()?.1 != Some(num) {
        set_pending(swap, None)?;
        return Ok(false);
    }
    install_locked(swap, num)?;
    Ok(true)
}

/// For a switch (under its lock): whether the active slot's live value is older than its slot,
/// so capture back must skip it. Drops the mark either way, as the slot is being left.
pub fn take_pending(swap: Swap<'_>, active: Option<i64>) -> Result<bool> {
    let waiting = pending(swap).is_some_and(|num| Some(num) == active);
    set_pending(swap, None)?;
    Ok(waiting)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::swap::fake::{FakeApps, FakeTool, seed, store};
    use crate::provider::swap::switch::{self, SwitchOptions};

    /// #1 active with an old live copy, and a newer copy sealed in its slot (as sync leaves it).
    fn newer_sealed(
        tool: &FakeTool,
    ) -> (
        crate::credentials::test_support::Sandbox,
        crate::provider::swap::SwapStore,
    ) {
        let (sb, s) = store();
        seed(&s, tool, "a:old");
        s.set_active(Some(1)).unwrap();
        seed(&s, tool, "a:new");
        (sb, s)
    }

    #[test]
    fn a_synced_sign_in_goes_live_at_once_when_the_tool_is_closed() {
        let tool = FakeTool::new(Some("a:old"));
        let (_sb, s) = newer_sealed(&tool);
        let apps = FakeApps::default();
        let swap = Swap {
            store: &s,
            tool: &tool,
            apps: &apps,
        };
        assert!(install(swap, 1).unwrap());
        assert_eq!(tool.live_text().as_deref(), Some("a:new"));
        assert_eq!(pending(swap), None);
    }

    #[test]
    fn it_waits_while_the_tool_runs_and_capture_back_never_undoes_it() {
        let tool = FakeTool::new(Some("a:old"));
        let (_sb, s) = newer_sealed(&tool);
        let apps = FakeApps::running(&[(9, "fake-cli")]);
        let swap = Swap {
            store: &s,
            tool: &tool,
            apps: &apps,
        };
        assert!(!install(swap, 1).unwrap());
        assert_eq!(pending(swap), Some(1));
        let rev = s.find("1").unwrap().rev;
        switch::settle(swap).unwrap();
        assert_eq!(
            s.find("1").unwrap().rev,
            rev,
            "the old live copy was not captured"
        );
        assert_eq!(s.sealed(&s.find("1").unwrap()).unwrap().expose(), "a:new");
        assert_eq!(tool.live_text().as_deref(), Some("a:old"), "still running");

        apps.running.lock().unwrap().clear();
        switch::settle(swap).unwrap();
        assert_eq!(
            tool.live_text().as_deref(),
            Some("a:new"),
            "installed once closed"
        );
        assert_eq!(pending(swap), None);
    }

    #[test]
    fn switching_away_keeps_the_newer_copy_in_its_slot() {
        let tool = FakeTool::new(Some("a:old"));
        let (_sb, s) = newer_sealed(&tool);
        seed(&s, &tool, "b:t");
        let apps = FakeApps::running(&[(9, "fake-cli")]);
        let swap = Swap {
            store: &s,
            tool: &tool,
            apps: &apps,
        };
        install(swap, 1).unwrap();
        let opts = SwitchOptions {
            reopen: false,
            now: 5,
        };
        switch::switch(swap, "2", opts).unwrap();
        assert_eq!(s.sealed(&s.find("1").unwrap()).unwrap().expose(), "a:new");
        assert_eq!(pending(swap), None);
    }
}
