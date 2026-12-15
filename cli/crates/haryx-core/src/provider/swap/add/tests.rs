//! Adding against the fake tool: park, clear, sign in, keep; put back on cancel and timeout.

use crate::error::Error;
use crate::provider::swap::add::{AddOptions, Added, SignInEnd, add};
use crate::provider::swap::fake::{FakeApps, FakeSignIn, FakeTool, seed, store};
use crate::provider::swap::store::Saved;
use crate::provider::swap::switch::{Capture, Swap};

fn opts() -> AddOptions {
    AddOptions {
        now: 500,
        ..AddOptions::default()
    }
}

#[test]
fn a_new_sign_in_is_saved_and_stays_live_after_parking_the_old_one() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    let runner = FakeSignIn::signs_in(&tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let added = add(
        swap,
        &runner,
        &AddOptions {
            alias: Some("work".into()),
            ..opts()
        },
    )
    .unwrap();
    let Added::Saved {
        account,
        saved,
        capture,
    } = added
    else {
        panic!("expected a saved account");
    };
    assert!(runner.saw_cleared.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!((account.num, saved), (2, Saved::Added));
    assert_eq!(account.alias.as_deref(), Some("work"));
    assert!(matches!(capture, Capture::SavedNew(ref a) if a.num == 1));
    assert_eq!(tool.live_text().as_deref(), Some("bob:t1"));
    assert_eq!(s.list().unwrap().1, Some(2));
    assert_eq!(s.switches(), vec![(500, 2)]);
}

#[test]
fn a_cancelled_sign_in_puts_the_parked_one_back() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    s.set_active(Some(1)).unwrap();
    let runner = FakeSignIn::ends(&tool, SignInEnd::Cancelled);
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let added = add(swap, &runner, &opts()).unwrap();
    assert!(matches!(added, Added::Cancelled { timed_out: false }));
    assert_eq!(tool.live_text().as_deref(), Some("alice:t1"));
    assert_eq!(s.list().unwrap().0.len(), 1);
    assert_eq!(s.list().unwrap().1, Some(1));
}

#[test]
fn a_timed_out_sign_in_puts_back_and_signed_out_stays_signed_out() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    let apps = FakeApps::default();
    let runner = FakeSignIn::ends(&tool, SignInEnd::TimedOut);
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let added = add(swap, &runner, &opts()).unwrap();
    assert!(matches!(added, Added::Cancelled { timed_out: true }));
    assert_eq!(tool.live_text(), None);
}

#[test]
fn login_again_must_be_the_same_account_or_the_parked_one_comes_back() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1"));
    let apps = FakeApps::default();
    seed(&s, &tool, "alice:t1");
    let runner = FakeSignIn::signs_in(&tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let into = AddOptions {
        into: Some(1),
        ..opts()
    };
    assert!(matches!(
        add(swap, &runner, &into),
        Err(Error::Validation(_))
    ));
    assert_eq!(tool.live_text().as_deref(), Some("alice:t1"));

    let runner = FakeSignIn::signs_in(&tool, "alice:t2");
    let Added::Saved { account, saved, .. } = add(swap, &runner, &into).unwrap() else {
        panic!("expected the slot signed in again");
    };
    assert_eq!((account.num, saved), (1, Saved::Updated));
    assert_eq!(tool.live_text().as_deref(), Some("alice:t2"));
}

#[test]
fn an_open_app_blocks_add_before_anything_is_parked() {
    let (_sb, s) = store();
    let tool = FakeTool::new(Some("alice:t1")).with_app();
    let apps = FakeApps::running(&[(9, "fake")]);
    let runner = FakeSignIn::signs_in(&tool, "bob:t1");
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    assert!(matches!(
        add(swap, &runner, &opts()),
        Err(Error::AppRunning { .. })
    ));
    assert_eq!(tool.live_text().as_deref(), Some("alice:t1"));
    assert!(s.list().unwrap().0.is_empty());
}
