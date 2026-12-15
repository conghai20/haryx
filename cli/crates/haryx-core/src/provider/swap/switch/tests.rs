//! Switching against the fake tool: capture back, restore on failure, `appRunning`, `--reopen`.

use std::sync::atomic::Ordering;

use crate::error::Error;
use crate::provider::swap::fake::{FakeApps, FakeTool, seed, store};
use crate::provider::swap::live::LiveStore;
use crate::provider::swap::switch::{Capture, Swap, SwitchOptions, settle, switch};
use crate::provider::swap::tool::Secret;

const AT: SwitchOptions = SwitchOptions {
    reopen: false,
    now: 1_000,
};

#[test]
fn switching_installs_the_slot_and_logs_it() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    s.set_active(Some(1)).unwrap();
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let done = switch(swap, "2", AT).unwrap();
    assert_eq!(tool.live_text().as_deref(), Some("bob:t1"));
    assert_eq!((done.account.num, done.previous), (2, Some(1)));
    assert_eq!(done.capture, Capture::Unchanged(1));
    assert_eq!(s.list().unwrap().1, Some(2));
    assert_eq!(s.switches(), vec![(1_000, 2)]);
}

#[test]
fn a_rotated_live_sign_in_is_captured_back_into_its_slot() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:rotated"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let done = switch(swap, "2", AT).unwrap();
    assert_eq!(done.capture, Capture::Kept(1));
    let alice = s.find("1").unwrap();
    assert_eq!(s.sealed(&alice).unwrap(), Secret::new("alice:rotated"));
}

#[test]
fn an_unknown_live_account_becomes_a_new_slot_and_unreadable_text_is_backed_up() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("carol:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let done = switch(swap, "1", AT).unwrap();
    assert!(matches!(done.capture, Capture::SavedNew(ref a) if a.num == 2));

    tool.live.write("not-a-sign-in").unwrap();
    let done = switch(swap, "1", AT).unwrap();
    let Capture::BackedUp(path) = done.capture else {
        panic!("expected a backup, got {:?}", done.capture);
    };
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not-a-sign-in");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_switch_that_does_not_take_puts_the_old_sign_in_back() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    s.set_active(Some(1)).unwrap();
    tool.garble_next_write.store(true, Ordering::SeqCst);
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    assert!(matches!(switch(swap, "2", AT), Err(Error::Switch(_))));
    assert_eq!(tool.live_text().as_deref(), Some("alice:t1"));
    assert_eq!(s.list().unwrap().1, Some(1));
    assert!(s.switches().is_empty());
}

#[test]
fn a_failed_write_leaves_the_live_sign_in_alone() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "bob:t1");
    tool.live.fail_writes.store(true, Ordering::SeqCst);
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    assert!(switch(swap, "1", AT).is_err());
    assert_eq!(tool.live_text().as_deref(), Some("alice:t1"));
    assert_eq!(s.list().unwrap().1, None);
}

#[test]
fn an_open_app_blocks_the_switch_unless_reopen() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1")).with_app();
    let apps = FakeApps::running(&[(42, "/Applications/Fake.app/Contents/MacOS/fake")]);
    seed(&s, &tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    match switch(swap, "1", AT) {
        Err(Error::AppRunning { app, pids }) => {
            assert_eq!((app.as_str(), pids), ("Fake", vec![42]))
        }
        other => panic!("expected appRunning, got {other:?}"),
    }
    assert_eq!(tool.live_text().as_deref(), Some("alice:t1"));

    let reopen = SwitchOptions { reopen: true, ..AT };
    let done = switch(swap, "1", reopen).unwrap();
    assert_eq!(done.reopened.map(|a| a.name), Some("Fake"));
    assert_eq!(*apps.quits.lock().unwrap(), vec![vec![42]]);
    assert_eq!(*apps.opens.lock().unwrap(), 1);
    assert_eq!(tool.live_text().as_deref(), Some("bob:t1"));
}

#[test]
fn running_cli_sessions_are_reported() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    let apps = FakeApps::running(&[(7, "/usr/local/bin/fake-cli")]);
    seed(&s, &tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    assert_eq!(switch(swap, "1", AT).unwrap().running_cli, vec![7]);
}

#[test]
fn settle_keeps_the_tools_rotation_and_drops_the_previous_value() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    switch(swap, "2", AT).unwrap();
    assert_eq!(tool.live.previous().unwrap().as_deref(), Some("alice:t1"));
    tool.live.write("bob:t2").unwrap();
    settle(swap).unwrap();
    assert_eq!(tool.live.previous().unwrap(), None);
    assert_eq!(
        s.sealed(&s.find("2").unwrap()).unwrap(),
        Secret::new("bob:t2")
    );
}

#[test]
fn a_registry_failure_after_the_install_puts_the_old_sign_in_back() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    s.set_active(Some(1)).unwrap();
    let registry = s.root().join("accounts.json");
    tool.after_next_write(move |_| {
        std::fs::remove_file(&registry).unwrap();
        std::fs::create_dir(&registry).unwrap();
    });
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    assert!(switch(swap, "2", AT).is_err());
    assert_eq!(tool.live_text().as_deref(), Some("alice:t1"));
}

#[test]
fn a_switch_log_failure_does_not_fail_the_switch() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    s.set_active(Some(1)).unwrap();
    std::fs::create_dir_all(s.root().join("switches.log")).unwrap();
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    switch(swap, "2", AT).unwrap();
    assert_eq!(tool.live_text().as_deref(), Some("bob:t1"));
    assert_eq!(s.list().unwrap().1, Some(2));
}

#[test]
fn a_failed_put_back_says_the_live_sign_in_may_be_mixed() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:secret-token");
    s.set_active(Some(1)).unwrap();
    tool.garble_next_write.store(true, Ordering::SeqCst);
    tool.after_next_write(|live| live.fail_writes.store(true, Ordering::SeqCst));
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let err = switch(swap, "2", AT).unwrap_err();
    assert!(matches!(err, Error::LiveMixed(_)), "{err:?}");
    let text = err.to_string();
    assert!(text.contains("mixed"), "{text}");
    assert!(text.contains("switch"), "{text}");
    assert!(
        !text.contains("secret-token") && !text.contains("t1"),
        "{text}"
    );
}

#[test]
fn settle_does_not_ask_for_the_identity_of_a_sign_in_a_slot_already_holds() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    switch(swap, "2", AT).unwrap();
    assert!(tool.live.previous().unwrap().is_some());
    let before = tool.identity_calls.load(Ordering::SeqCst);

    settle(swap).unwrap();
    settle(swap).unwrap();

    assert_eq!(tool.identity_calls.load(Ordering::SeqCst), before);
    assert_eq!(tool.live.previous().unwrap(), None);
}

#[test]
fn settle_leaves_the_previous_value_when_the_live_sign_in_is_another_slots() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    seed(&s, &tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    switch(swap, "2", AT).unwrap();
    tool.live.write("alice:t1").unwrap();
    let before = tool.identity_calls.load(Ordering::SeqCst);

    settle(swap).unwrap();

    assert_eq!(tool.identity_calls.load(Ordering::SeqCst), before);
    assert!(tool.live.previous().unwrap().is_some());
}
