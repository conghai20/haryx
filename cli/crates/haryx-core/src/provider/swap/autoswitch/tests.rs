//! The swap auto-switch policy against the fake tool, and Grok's refresh-before-switch against a
//! local token stub (no network).

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::oauth::tests::stub::{Reply, Stub};
use crate::provider::lease::{self, Lease};
use crate::provider::swap::SwapStore;
use crate::provider::swap::fake::{FakeApps, FakeTool, seed, store};
use crate::provider::swap::grok::{Endpoints, GrokTool};
use crate::provider::swap::tool::{Secret, Tool, Usage, UsageWindow};

const NOW: i64 = 1_800_000_000;

fn reading(pct: f64) -> Result<Usage, String> {
    Ok(Usage {
        plan: None,
        windows: vec![
            UsageWindow {
                kind: "month",
                utilization: pct / 2.0,
                resets_at: None,
                period_s: None,
            },
            UsageWindow {
                kind: "day",
                utilization: pct,
                resets_at: None,
                period_s: None,
            },
        ],
        read_at: NOW,
    })
}

fn on() -> Settings {
    Settings {
        auto_switch: true,
        ..Settings::default()
    }
}

fn three(tool: &FakeTool) -> (crate::credentials::test_support::Sandbox, SwapStore) {
    let (sb, s) = store();
    for who in ["a", "b", "c"] {
        seed(&s, tool, &format!("{who}:t1"));
    }
    s.set_active(Some(1)).unwrap();
    (sb, s)
}

#[test]
fn picks_the_signed_in_account_with_most_left_by_its_tightest_window() {
    let tool = FakeTool::new(Some("a:t1"));
    let (_sb, s) = three(&tool);
    let (accounts, active) = s.list().unwrap();
    let usage = UsageBySlot::from([(1, reading(97.0)), (2, reading(40.0)), (3, reading(10.0))]);
    let (from, used, to) = candidates(&accounts, active, &usage, &on()).unwrap();
    assert_eq!(
        (from.num, used),
        (1, 97.0),
        "the day window binds, not the month"
    );
    assert_eq!(to.iter().map(|a| a.num).collect::<Vec<_>>(), vec![3, 2]);

    s.set_signed_in(3, false).unwrap();
    let (accounts, _) = s.list().unwrap();
    let (_, _, to) = candidates(&accounts, active, &usage, &on()).unwrap();
    assert_eq!(to[0].num, 2, "a signed-out account is never a target");
}

#[test]
fn stays_when_off_below_the_threshold_unread_or_nothing_has_room() {
    let tool = FakeTool::new(Some("a:t1"));
    let (_sb, s) = three(&tool);
    let (accounts, active) = s.list().unwrap();
    let hot = UsageBySlot::from([(1, reading(97.0)), (2, reading(10.0))]);
    assert!(candidates(&accounts, active, &hot, &Settings::default()).is_none());
    let cool = UsageBySlot::from([(1, reading(50.0)), (2, reading(10.0))]);
    assert!(candidates(&accounts, active, &cool, &on()).is_none());
    let full = UsageBySlot::from([(1, reading(97.0)), (2, reading(96.0)), (3, reading(99.0))]);
    assert!(candidates(&accounts, active, &full, &on()).is_none());
    let unread = UsageBySlot::from([(1, reading(97.0)), (2, Err("offline".into()))]);
    assert!(candidates(&accounts, active, &unread, &on()).is_none());
}

#[test]
fn check_switches_the_live_sign_in_and_says_running_sessions_stay() {
    let tool = FakeTool::new(Some("a:t1"));
    let (_sb, s) = three(&tool);
    let apps = FakeApps::running(&[(7, "fake-cli")]);
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let usage = UsageBySlot::from([(1, reading(99.0)), (2, reading(20.0))]);
    assert!(
        check(swap, &usage, NOW).unwrap().is_none(),
        "off by default"
    );

    s.set_settings(on()).unwrap();
    let (d, done) = check(swap, &usage, NOW).unwrap().unwrap();
    assert_eq!((d.from.num, d.to.num), (1, 2));
    assert_eq!(tool.live_text().as_deref(), Some("b:t1"));
    assert_eq!(s.list().unwrap().1, Some(2));
    assert_eq!(done.running_cli, vec![7]);
    let text = message(Provider::Grok, &d);
    assert!(text.contains("a@x.com is at 99%"), "{text}");
    assert!(text.contains("new sessions use b@x.com"), "{text}");
}

#[test]
fn the_threshold_is_kept_between_fifty_and_a_hundred() {
    let (_sb, s) = store();
    assert_eq!(s.settings().unwrap(), Settings::default());
    let low = Settings {
        threshold: 10.0,
        ..on()
    };
    assert!(s.set_settings(low).is_err());
    let set = Settings {
        threshold: 80.0,
        ..on()
    };
    s.set_settings(set.clone()).unwrap();
    assert_eq!(s.settings().unwrap(), set);
}

#[test]
fn the_background_check_runs_only_while_on_and_every_five_minutes() {
    assert!(background_due(None, 1000));
    assert!(!background_due(Some(1000), 1000 + BACKGROUND_EVERY_S - 1));
    assert!(background_due(Some(1000), 1000 + BACKGROUND_EVERY_S));
    assert!(background_due(Some(5000), 1000), "a clock set back");

    let tool = FakeTool::new(Some("a:t1"));
    let (_sb, s) = three(&tool);
    let apps = FakeApps::default();
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let mark = s.root().join(BACKGROUND_MARK);
    assert!(background(swap, 1000).unwrap().is_empty());
    assert!(!mark.exists(), "auto-switch is off");
    s.set_settings(on()).unwrap();
    // The fake tool has no usage, so nothing switches; the pass is still recorded.
    assert!(background(swap, 1000).unwrap().is_empty());
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), "1000");
    background(swap, 1100).unwrap();
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), "1000", "not due");
}

fn grok_sign_in(user: &str, rt: &str, expires_at: i64) -> Secret {
    Secret::new(
        json!({
            "key": format!("access-{user}"),
            "auth_mode": "oidc",
            "user_id": user,
            "email": format!("{user}@example.com"),
            "refresh_token": rt,
            "expires_at": jiff::Timestamp::from_second(expires_at).unwrap().to_string(),
        })
        .to_string(),
    )
}

/// A Grok store: #1 active (u-1), #2 parked and about to expire (u-2).
fn grok_pair(
    dir: &TempDir,
    base: &str,
) -> (
    crate::credentials::test_support::Sandbox,
    SwapStore,
    GrokTool,
) {
    let endpoints = Endpoints {
        proxy: format!("{base}/v1"),
        token: format!("{base}/oauth2/token"),
    };
    let tool = GrokTool::at(&dir.path().join("auth.json"), endpoints);
    let (sb, s) = store();
    for (user, expires) in [("u-1", NOW + 3600), ("u-2", NOW + 30)] {
        let secret = grok_sign_in(user, &format!("rt-{user}"), expires);
        let identity = tool.identity(&secret).unwrap();
        s.save(&secret, &identity, None, None, 1).unwrap();
    }
    tool.write_live(&s.sealed(&s.find("1").unwrap()).unwrap())
        .unwrap();
    s.set_active(Some(1)).unwrap();
    s.set_settings(on()).unwrap();
    (sb, s, tool)
}

#[test]
fn a_grok_target_is_refreshed_and_sealed_before_it_goes_live() {
    let stub = Stub::start(|_| {
        Reply::json(
            200,
            r#"{"access_token":"new-a","refresh_token":"rt-rotated","expires_in":3600}"#,
        )
    });
    let dir = TempDir::new().unwrap();
    let (_sb, s, tool) = grok_pair(&dir, stub.base());
    let apps = FakeApps::default();
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let usage = UsageBySlot::from([(1, reading(98.0)), (2, reading(5.0))]);
    let (d, _) = check(swap, &usage, NOW).unwrap().unwrap();
    assert_eq!(d.to.num, 2);
    assert_eq!(stub.requests().len(), 1);
    let live = tool.read_live().unwrap().unwrap();
    assert!(
        live.expose().contains("rt-rotated"),
        "the refreshed copy went live"
    );
    assert!(
        s.sealed(&s.find("2").unwrap())
            .unwrap()
            .expose()
            .contains("rt-rotated")
    );
}

#[test]
fn a_grok_target_another_machine_refreshes_is_passed_over() {
    let stub = Stub::start(|_| Reply::json(500, "{}"));
    let dir = TempDir::new().unwrap();
    let (_sb, s, tool) = grok_pair(&dir, stub.base());
    let theirs = Lease {
        by: "other".into(),
        mine: false,
        until: NOW + 3600,
        confirmed: true,
    };
    lease::record(&s, &s.find("2").unwrap().identity, Some(theirs)).unwrap();
    let apps = FakeApps::default();
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let usage = UsageBySlot::from([(1, reading(98.0)), (2, reading(5.0))]);
    assert!(check(swap, &usage, NOW).unwrap().is_none());
    assert!(
        stub.requests().is_empty(),
        "no refresh under another machine's lease"
    );
    assert_eq!(s.list().unwrap().1, Some(1), "stays on the active account");
}

#[test]
fn an_open_editor_app_is_never_quit_and_the_held_switch_is_told_once() {
    let tool = FakeTool::new(Some("a:t1")).with_app();
    let (_sb, s) = three(&tool);
    s.set_settings(on()).unwrap();
    let app = tool.app().unwrap();
    let apps = FakeApps::running(&[(9, app.processes[0])]);
    let swap = Swap {
        store: &s,
        tool: &tool,
        apps: &apps,
    };
    let usage = UsageBySlot::from([(1, reading(99.0)), (2, reading(20.0))]);
    assert!(check(swap, &usage, NOW).unwrap().is_none());
    assert!(apps.quits.lock().unwrap().is_empty(), "never quit");
    assert_eq!(s.list().unwrap().1, Some(1));

    let told = held_back(swap, &usage).unwrap().unwrap();
    assert!(told.contains("a@x.com is at 99%"), "{told}");
    assert!(
        told.contains(&format!("Close {} to switch to b@x.com", app.name)),
        "{told}"
    );
    assert!(told.contains("switch 2 --reopen"), "{told}");
    assert!(held_back(swap, &usage).unwrap().is_none(), "told once");

    // Below the threshold again: the mark goes, so a later hold is told again.
    let calm = UsageBySlot::from([(1, reading(10.0)), (2, reading(20.0))]);
    assert!(held_back(swap, &calm).unwrap().is_none());
    assert!(held_back(swap, &usage).unwrap().is_some());

    // Closed: the switch happens.
    apps.running.lock().unwrap().clear();
    let (d, _) = check(swap, &usage, NOW).unwrap().unwrap();
    assert_eq!(d.to.num, 2);
}
