//! Switching and every repair case, against a file-store `CODEX_HOME`.

use super::*;
use crate::provider::codex::store::tests::{auth, store};
use serde_json::Value;

fn refreshed_at(a: &AuthJson, iso: &str) -> AuthJson {
    let mut v: Value = serde_json::from_str(&a.to_compact()).unwrap();
    v["last_refresh"] = Value::String(iso.into());
    AuthJson::parse(&v.to_string()).unwrap()
}

fn two_accounts(s: &CodexStore) -> (Account, Account) {
    let (a, _) = s
        .save(&auth("a@x.com", "a1"), Some("home"), None, 1)
        .unwrap();
    let (b, _) = s
        .save(&auth("b@x.com", "b1"), Some("work"), None, 1)
        .unwrap();
    (a, b)
}

fn live_email(s: &CodexStore) -> Option<String> {
    s.live().unwrap().read().unwrap()?.identity().unwrap().email
}

#[test]
fn switch_installs_the_slot_and_logs_it() {
    let (_sb, s) = store();
    let (a, b) = two_accounts(&s);
    let done = switch(&s, "home", 100).unwrap();
    assert_eq!(done.captured, Capture::Empty);
    assert_eq!(live_email(&s).as_deref(), Some("a@x.com"));
    let done = switch(&s, "work", 200).unwrap();
    assert_eq!(done.previous.map(|p| p.num), Some(a.num));
    assert_eq!(
        done.captured,
        Capture::Kept {
            num: a.num,
            updated: false
        }
    );
    assert_eq!(live_email(&s).as_deref(), Some("b@x.com"));
    assert_eq!(s.list().unwrap().1, Some(b.num));
    assert_eq!(s.switches(), vec![(100, a.num), (200, b.num)]);
}

#[test]
fn switch_captures_tokens_codex_rotated_in_the_live_sign_in() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    // Codex refreshed account A while it was live.
    let rotated = refreshed_at(&auth("a@x.com", "a2"), "2026-12-05T00:00:00Z");
    s.live().unwrap().write(&rotated).unwrap();
    let done = switch(&s, "work", 200).unwrap();
    assert_eq!(
        done.captured,
        Capture::Kept {
            num: a.num,
            updated: true
        }
    );
    let a = s.resolve("home").unwrap();
    assert_eq!(s.sealed(&a).unwrap().refresh_token(), Some("rt-a2"));
    // And switching back installs the rotated tokens, not the revoked ones.
    switch(&s, "home", 300).unwrap();
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(live.refresh_token(), Some("rt-a2"));
}

#[test]
fn switch_saves_an_unknown_live_sign_in_instead_of_losing_it() {
    let (_sb, s) = store();
    two_accounts(&s);
    s.live().unwrap().write(&auth("c@x.com", "c1")).unwrap();
    let done = switch(&s, "home", 100).unwrap();
    let Capture::SavedNew(c) = done.captured else {
        panic!("not saved: {:?}", done.captured)
    };
    assert_eq!(c.email.as_deref(), Some("c@x.com"));
    assert_eq!(s.sealed(&c).unwrap().refresh_token(), Some("rt-c1"));
}

#[test]
fn an_older_live_copy_does_not_replace_a_newer_slot_copy() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    s.store_rotation(
        a.num,
        &refreshed_at(&auth("a@x.com", "a3"), "2026-12-06T00:00:00Z"),
    )
    .unwrap();
    s.live()
        .unwrap()
        .write(&refreshed_at(
            &auth("a@x.com", "a2"),
            "2026-12-02T00:00:00Z",
        ))
        .unwrap();
    s.set_active(Some(a.num)).unwrap();
    assert_eq!(repair(&s).unwrap(), Repair::Clean);
    assert_eq!(s.sealed(&a).unwrap().refresh_token(), Some("rt-a3"));
}

#[test]
fn repair_clean_keeps_rotated_tokens_of_the_active_slot() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    assert_eq!(repair(&s).unwrap(), Repair::Clean);
    s.live()
        .unwrap()
        .write(&refreshed_at(
            &auth("a@x.com", "a2"),
            "2026-12-05T00:00:00Z",
        ))
        .unwrap();
    assert_eq!(repair(&s).unwrap(), Repair::Clean);
    assert_eq!(s.sealed(&a).unwrap().refresh_token(), Some("rt-a2"));
}

#[test]
fn repair_puts_the_active_slot_back_after_a_running_session_wrote_its_own() {
    let (_sb, s) = store();
    let (a, b) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    switch(&s, "work", 200).unwrap();
    // A session started on A refreshes and writes A's new tokens over B.
    let a2 = refreshed_at(&auth("a@x.com", "a2"), "2026-12-05T00:00:00Z");
    s.live().unwrap().write(&a2).unwrap();
    let Repair::Reinstalled { intruder, active } = repair(&s).unwrap() else {
        panic!("not repaired")
    };
    assert_eq!((intruder.num, active.num), (a.num, b.num));
    assert_eq!(live_email(&s).as_deref(), Some("b@x.com"));
    let a = s.resolve("home").unwrap();
    assert_eq!(
        s.sealed(&a).unwrap().refresh_token(),
        Some("rt-a2"),
        "A's newest refresh token kept: its old copy was just revoked"
    );
    assert_eq!(s.list().unwrap().1, Some(b.num));
}

#[test]
fn repair_leaves_an_unknown_sign_in_alone() {
    let (_sb, s) = store();
    two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    s.live().unwrap().write(&auth("c@x.com", "c1")).unwrap();
    assert_eq!(repair(&s).unwrap(), Repair::Unknown("c@x.com".into()));
    assert_eq!(live_email(&s).as_deref(), Some("c@x.com"));
    assert_eq!(s.list().unwrap().0.len(), 2);
}

#[test]
fn repair_adopts_a_known_sign_in_when_nothing_is_active() {
    let (_sb, s) = store();
    let (_, b) = two_accounts(&s);
    s.live().unwrap().write(&auth("b@x.com", "b1")).unwrap();
    assert_eq!(repair(&s).unwrap(), Repair::Adopted(b.clone()));
    assert_eq!(s.list().unwrap().1, Some(b.num));
}

#[test]
fn repair_is_idle_without_a_live_sign_in() {
    let (_sb, s) = store();
    two_accounts(&s);
    assert_eq!(repair(&s).unwrap(), Repair::Idle);
}

#[test]
fn save_current_adds_the_live_sign_in_and_marks_it_active() {
    let (_sb, s) = store();
    assert!(save_current(&s, None, 1).is_err());
    s.live().unwrap().write(&auth("c@x.com", "c1")).unwrap();
    let (c, saved) = save_current(&s, Some("me"), 1).unwrap();
    assert_eq!(saved, Saved::Added);
    assert_eq!(s.list().unwrap().1, Some(c.num));
}

#[test]
fn an_account_added_while_codex_is_signed_out_becomes_live() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    let done = activate_added(&s, &a, 100).unwrap().expect("activated");
    assert_eq!(done.captured, Capture::Empty);
    assert_eq!(live_email(&s).as_deref(), Some("a@x.com"));
    assert_eq!(s.list().unwrap().1, Some(a.num));
}

#[test]
fn an_added_account_never_replaces_another_live_sign_in() {
    let (_sb, s) = store();
    let (a, b) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    assert!(activate_added(&s, &b, 200).unwrap().is_none());
    assert_eq!(live_email(&s).as_deref(), Some("a@x.com"));
    assert_eq!(s.list().unwrap().1, Some(a.num));
}

#[test]
fn signing_the_active_account_in_again_installs_its_fresh_tokens() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    let fresh = refreshed_at(&auth("a@x.com", "a9"), "2026-12-08T00:00:00Z");
    s.save(&fresh, None, Some(a.num), 200).unwrap();
    assert!(activate_added(&s, &a, 200).unwrap().is_some());
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(live.refresh_token(), Some("rt-a9"));
}

#[test]
fn ephemeral_store_refuses_to_switch() {
    let (_sb, s) = store();
    two_accounts(&s);
    std::fs::write(
        s.codex_home().join("config.toml"),
        "cli_auth_credentials_store = \"ephemeral\"\n",
    )
    .unwrap();
    let err = switch(&s, "home", 1).unwrap_err();
    assert!(err.to_string().contains("ephemeral"), "{err}");
}

#[test]
fn the_running_warning_names_the_old_account() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    assert_eq!(running_warning(Some(&a), &[]), None);
    let msg = running_warning(Some(&a), &["codex".into()]).unwrap();
    assert!(
        msg.contains("stay on a@x.com (home) until restarted"),
        "{msg}"
    );
}

/// Account A active and live at `live_at`; then the slot's copy of A replaced by one refreshed at
/// `synced_at` (as a sync, or a refresh made here, would leave it).
fn synced_over_live(s: &CodexStore, live_at: &str, synced_at: &str) -> Account {
    let (a, _) = two_accounts(s);
    let live = refreshed_at(&auth("a@x.com", "a1"), live_at);
    s.save(&live, None, Some(a.num), 2).unwrap();
    switch(s, "home", 100).unwrap();
    let slot_copy = refreshed_at(&auth("a@x.com", "a9"), synced_at);
    s.store_rotation(a.num, &slot_copy).unwrap()
}

#[test]
fn sync_live_installs_a_newer_synced_copy_of_the_live_account() {
    let (_sb, s) = store();
    synced_over_live(&s, "2026-12-01T00:00:00Z", "2026-12-05T00:00:00Z");
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Installed);
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(live.refresh_token(), Some("rt-a9"));
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Idle);
}

#[test]
fn sync_live_waits_while_codex_runs() {
    let (_sb, s) = store();
    synced_over_live(&s, "2026-12-01T00:00:00Z", "2026-12-05T00:00:00Z");
    assert_eq!(sync_live(&s, true).unwrap(), LiveSync::Waiting);
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(
        live.refresh_token(),
        Some("rt-a1"),
        "left alone while Codex runs"
    );
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Installed);
}

#[test]
fn sync_live_captures_a_newer_live_copy_instead_of_installing_an_older_one() {
    let (_sb, s) = store();
    let a = synced_over_live(&s, "2026-12-06T00:00:00Z", "2026-12-05T00:00:00Z");
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Captured);
    let a2 = s.resolve("home").unwrap();
    assert_eq!(
        a2.rev,
        a.rev + 1,
        "a captured rotation is published with rev + 1"
    );
    assert_eq!(s.sealed(&a2).unwrap().refresh_token(), Some("rt-a1"));
}

#[test]
fn sync_live_never_installs_over_another_accounts_live_sign_in() {
    let (_sb, s) = store();
    synced_over_live(&s, "2026-12-01T00:00:00Z", "2026-12-05T00:00:00Z");
    // A session signed in as B since; the synced copy of A must not replace it.
    let b = refreshed_at(&auth("b@x.com", "b2"), "2026-12-02T00:00:00Z");
    s.live().unwrap().write(&b).unwrap();
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Idle);
    assert_eq!(live_email(&s).as_deref(), Some("b@x.com"));
}

#[test]
fn a_live_sign_in_haryx_cannot_keep_is_backed_up_before_a_switch() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    for (n, text) in [
        "{ not json",
        r#"{"auth_mode":"something-else","tokens":null}"#,
    ]
    .into_iter()
    .enumerate()
    {
        std::fs::write(s.codex_home().join("auth.json"), text).unwrap();
        let now = 500 + n as i64;
        let done = switch(&s, "home", now).unwrap();
        let Capture::BackedUp(path) = done.captured else {
            panic!("{:?}", done.captured)
        };
        assert_eq!(
            path,
            s.root().join("backup").join(format!("auth-{now}.json"))
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert_eq!(live_email(&s).as_deref(), Some("a@x.com"));
        assert_eq!(s.list().unwrap().1, Some(a.num));
    }
}

fn without_last_refresh(a: &AuthJson, iat: i64) -> AuthJson {
    let mut v: Value = serde_json::from_str(&a.to_compact()).unwrap();
    v.as_object_mut().unwrap().remove("last_refresh");
    v["tokens"]["access_token"] = Value::String(crate::provider::codex::auth::tests::jwt(
        &serde_json::json!({"iat": iat, "exp": iat + 3600}),
    ));
    AuthJson::parse(&v.to_string()).unwrap()
}

#[test]
fn sync_live_prefers_the_sealed_copy_on_a_tie() {
    let (_sb, s) = store();
    synced_over_live(&s, "2026-12-05T00:00:00Z", "2026-12-05T00:00:00Z");
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Installed);
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(live.refresh_token(), Some("rt-a9"));
}

#[test]
fn without_last_refresh_the_access_token_iat_decides() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    // Sealed: issued at 2000. Live without last_refresh, issued earlier: the sealed copy wins.
    let sealed = without_last_refresh(&auth("a@x.com", "sealed"), 2000);
    s.store_rotation(a.num, &sealed).unwrap();
    let older_live = without_last_refresh(&auth("a@x.com", "old"), 1000);
    s.live().unwrap().write(&older_live).unwrap();
    assert_eq!(repair(&s).unwrap(), Repair::Clean);
    let slot = s.resolve("home").unwrap();
    assert_eq!(s.sealed(&slot).unwrap().refresh_token(), Some("rt-sealed"));
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Installed);
    // A live copy issued later is captured.
    let newer_live = without_last_refresh(&auth("a@x.com", "new"), 3000);
    s.live().unwrap().write(&newer_live).unwrap();
    assert_eq!(sync_live(&s, false).unwrap(), LiveSync::Captured);
    let slot = s.resolve("home").unwrap();
    assert_eq!(s.sealed(&slot).unwrap().refresh_token(), Some("rt-new"));
}

#[test]
fn a_live_copy_without_last_refresh_and_equal_token_times_keeps_the_sealed_one() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    let mut v: Value = serde_json::from_str(&auth("a@x.com", "x").to_compact()).unwrap();
    v.as_object_mut().unwrap().remove("last_refresh");
    s.live()
        .unwrap()
        .write(&AuthJson::parse(&v.to_string()).unwrap())
        .unwrap();
    repair(&s).unwrap();
    assert_eq!(s.sealed(&a).unwrap().refresh_token(), Some("rt-a1"));
}

#[test]
fn switch_waits_for_a_refresh_codex_makes_under_its_lock() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    let auth_file = s.codex_home().join(crate::provider::codex::live::AUTH_FILE);
    let lock_path = s.codex_home().join(crate::provider::codex::live::AUTH_LOCK);
    // A running Codex takes auth.lock, refreshes account A over the network, and writes the
    // rotated tokens before letting go.
    let codex =
        crate::locking::FileLock::lock(&lock_path, std::time::Duration::from_secs(5)).unwrap();
    let rotated = refreshed_at(&auth("a@x.com", "a2"), "2026-12-05T00:00:00Z");
    let switching = std::thread::scope(|scope| {
        let handle = scope.spawn(|| switch(&s, "work", 200));
        std::thread::sleep(std::time::Duration::from_millis(400));
        std::fs::write(&auth_file, rotated.to_pretty()).unwrap();
        drop(codex);
        handle.join().unwrap()
    });
    let done = switching.unwrap();
    assert_eq!(
        done.captured,
        Capture::Kept {
            num: a.num,
            updated: true
        },
        "the switch read the live sign-in after Codex's refresh"
    );
    let a = s.resolve("home").unwrap();
    assert_eq!(s.sealed(&a).unwrap().refresh_token(), Some("rt-a2"));
}

#[test]
fn the_live_lock_is_held_from_read_to_write() {
    let (_sb, s) = store();
    let live = s.live().unwrap();
    let held = live.lock().unwrap();
    // A write under the held lock does not wait on itself.
    live.write_locked(&held, &auth("a@x.com", "a1")).unwrap();
    // Anyone else, Codex included, waits.
    let lock_path = s.codex_home().join(crate::provider::codex::live::AUTH_LOCK);
    let mut other = crate::locking::FileLock::new(&lock_path, std::time::Duration::from_millis(50));
    assert!(!other.acquire(None).unwrap());
    drop(held);
    assert!(other.acquire(None).unwrap());
}

/// `auth` with Codex's `other_sessions` beside it, as Codex writes when two accounts are signed in.
fn with_other(a: &AuthJson, other: &AuthJson) -> AuthJson {
    let mut v: Value = serde_json::from_str(&a.to_compact()).unwrap();
    let other: Value = serde_json::from_str(&other.to_compact()).unwrap();
    v["other_sessions"] = Value::Array(vec![other]);
    AuthJson::parse(&v.to_string()).unwrap()
}

/// Codex replacing `auth.json` itself.
fn codex_writes(s: &CodexStore, a: &AuthJson) {
    let path = s.codex_home().join(crate::provider::codex::live::AUTH_FILE);
    std::fs::write(path, a.to_pretty()).unwrap();
}

#[test]
fn slots_never_keep_codexs_other_sessions() {
    let (_sb, s) = store();
    let (a, _) = two_accounts(&s);
    switch(&s, "home", 100).unwrap();
    // Codex signed in a second account beside A, and later rotated its tokens.
    let other_v1 = auth("c@x.com", "c1");
    let rotated = refreshed_at(&auth("a@x.com", "a2"), "2026-12-05T00:00:00Z");
    codex_writes(&s, &with_other(&rotated, &other_v1));
    switch(&s, "work", 200).unwrap();
    let sealed = s.sealed(&s.resolve("home").unwrap()).unwrap();
    assert_eq!(sealed.refresh_token(), Some("rt-a2"));
    assert!(sealed.other_sessions().is_none(), "slot A keeps A alone");
    // The live sign-in is B's, and still has Codex's other sign-in.
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(live_email(&s).as_deref(), Some("b@x.com"));
    assert_eq!(
        live.other_sessions().unwrap()[0]["tokens"]["refresh_token"],
        "rt-c1"
    );
    // Codex rotates the other sign-in's tokens; switching back keeps the rotated ones, not a copy
    // from a slot.
    let other_v2 = auth("c@x.com", "c2");
    let b_live = live.without_other_sessions();
    codex_writes(&s, &with_other(&b_live, &other_v2));
    switch(&s, "home", 300).unwrap();
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(live.refresh_token(), Some("rt-a2"));
    assert_eq!(
        live.other_sessions().unwrap()[0]["tokens"]["refresh_token"],
        "rt-c2"
    );
    assert_eq!(s.list().unwrap().0.len(), 2, "no slot made for C");
    assert!(s.sealed(&a).unwrap().other_sessions().is_none());
}
