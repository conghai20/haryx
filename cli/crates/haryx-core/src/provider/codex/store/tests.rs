//! The Codex slots against a sandboxed home and an in-memory keyring.

use super::*;
use crate::credentials::test_support::Sandbox;
use crate::provider::codex::auth::tests::chatgpt_auth;

/// A store with its live `CODEX_HOME` at `~/.codex` and its system folder in the sandbox. The live
/// keyring is the sandbox's fake keychain too.
pub(crate) fn store() -> (Sandbox, CodexStore) {
    let sb = Sandbox::linux();
    let mut env = sb.env.clone();
    env.haryx_home = Some(sb.store_root().into_os_string());
    let home = sb.dir(".codex");
    let system = sb.dir("etc-codex");
    let store = CodexStore::new(
        &env,
        home,
        sb.keychain.clone(),
        sb.keychain.clone(),
        sb.tunables,
    )
    .unwrap()
    .with_system_dir(Some(system));
    (sb, store)
}

pub(crate) fn auth(email: &str, tag: &str) -> AuthJson {
    let id = email.split('@').next().unwrap();
    AuthJson::parse(&chatgpt_auth(
        email,
        &format!("acct-{id}"),
        &format!("user-{id}"),
        tag,
    ))
    .unwrap()
}

#[test]
fn saving_the_same_identity_updates_its_slot() {
    let (_sb, s) = store();
    let (a, saved) = s
        .save(&auth("a@x.com", "1"), Some("home"), None, 10)
        .unwrap();
    assert_eq!((a.num, saved, a.rev), (1, Saved::Added, 1));
    let (b, _) = s.save(&auth("b@x.com", "1"), None, None, 11).unwrap();
    assert_eq!(b.num, 2);
    let (again, saved) = s.save(&auth("a@x.com", "2"), None, None, 12).unwrap();
    assert_eq!((again.num, saved, again.rev), (1, Saved::Updated, 2));
    assert_eq!(again.alias.as_deref(), Some("home"), "alias kept");
    assert_eq!(s.sealed(&again).unwrap().refresh_token(), Some("rt-2"));
    assert_eq!(s.list().unwrap().0.len(), 2);
}

#[test]
fn sign_in_again_must_be_the_same_account() {
    let (_sb, s) = store();
    s.save(&auth("a@x.com", "1"), None, None, 10).unwrap();
    assert!(s.save(&auth("b@x.com", "1"), None, Some(1), 11).is_err());
    s.set_signed_in(1, false).unwrap();
    let (a, _) = s.save(&auth("a@x.com", "2"), None, Some(1), 12).unwrap();
    assert!(a.signed_in);
}

#[test]
fn rotation_is_refused_for_another_identity() {
    let (_sb, s) = store();
    s.save(&auth("a@x.com", "1"), None, None, 10).unwrap();
    assert!(s.store_rotation(1, &auth("b@x.com", "1")).is_err());
    let a = s.store_rotation(1, &auth("a@x.com", "9")).unwrap();
    assert_eq!(a.rev, 2);
    assert_eq!(s.sealed(&a).unwrap().refresh_token(), Some("rt-9"));
}

#[test]
fn alias_remove_and_switch_log() {
    let (_sb, s) = store();
    s.save(&auth("a@x.com", "1"), None, None, 10).unwrap();
    s.save(&auth("b@x.com", "1"), None, None, 10).unwrap();
    s.set_alias("2", Some("work")).unwrap();
    assert!(s.set_alias("1", Some("WORK")).is_err());
    assert_eq!(s.resolve("work").unwrap().num, 2);
    s.set_active(Some(2)).unwrap();
    s.log_switch(100, 2).unwrap();
    s.log_switch(200, 1).unwrap();
    assert_eq!(s.switches(), vec![(100, 2), (200, 1)]);
    let removed = s.remove("work").unwrap();
    assert!(s.sealed(&removed).is_err());
    assert_eq!(s.list().unwrap(), (vec![s.resolve("1").unwrap()], None));
}

#[test]
fn the_registry_holds_no_token() {
    let (_sb, s) = store();
    s.save(&auth("a@x.com", "secret"), None, None, 10).unwrap();
    let text = std::fs::read_to_string(s.root().join("sequence.json")).unwrap();
    assert!(!text.contains("rt-secret"));
    assert!(!text.contains("eyJ"));
}

#[test]
fn settings_default_off_and_validate() {
    let (_sb, s) = store();
    assert_eq!(s.settings().unwrap(), Settings::default());
    assert!(!Settings::default().auto_switch);
    let bad = Settings {
        threshold: 0.0,
        ..Settings::default()
    };
    assert!(s.set_settings(bad).is_err());
}

#[test]
fn a_synced_sign_in_keeps_its_rev_and_signed_in_state() {
    let (_sb, s) = store();
    let (a, _) = s
        .save(&auth("a@x.com", "a1"), Some("home"), None, 1)
        .unwrap();
    let synced = Synced {
        auth: auth("a@x.com", "a7"),
        rev: 7,
        signed_in: false,
    };
    let taken = s.take_synced(&synced, 2).unwrap();
    assert_eq!((taken.num, taken.rev, taken.signed_in), (a.num, 7, false));
    assert_eq!(taken.alias.as_deref(), Some("home"));
    assert_eq!(s.sealed(&taken).unwrap().refresh_token(), Some("rt-a7"));
    let other = Synced {
        auth: auth("b@x.com", "b3"),
        rev: 3,
        signed_in: true,
    };
    let added = s.take_synced(&other, 3).unwrap();
    assert_eq!((added.num, added.rev, added.added_at), (a.num + 1, 3, 3));
}

fn refreshed(email: &str, tag: &str, iso: &str) -> AuthJson {
    let mut v: serde_json::Value = serde_json::from_str(&auth(email, tag).to_compact()).unwrap();
    v["last_refresh"] = serde_json::Value::String(iso.into());
    AuthJson::parse(&v.to_string()).unwrap()
}

#[test]
fn rev_moves_only_when_the_sign_in_or_signed_in_changes() {
    let (_sb, s) = store();
    let (a, _) = s.save(&auth("a@x.com", "a1"), None, None, 1).unwrap();
    let (again, _) = s.save(&auth("a@x.com", "a1"), None, None, 2).unwrap();
    assert_eq!(again.rev, a.rev, "the same sign-in saved again");
    assert_eq!(
        s.store_rotation(a.num, &auth("a@x.com", "a1")).unwrap().rev,
        a.rev
    );
    let rotated = s.store_rotation(a.num, &auth("a@x.com", "a2")).unwrap();
    assert_eq!(rotated.rev, a.rev + 1);
    s.set_signed_in(a.num, false).unwrap();
    assert_eq!(s.resolve("1").unwrap().rev, a.rev + 2, "a sign-out spreads");
    s.set_signed_in(a.num, false).unwrap();
    assert_eq!(s.resolve("1").unwrap().rev, a.rev + 2);
    let (back, _) = s.save(&auth("a@x.com", "a2"), None, None, 3).unwrap();
    assert_eq!(
        (back.rev, back.signed_in),
        (a.rev + 3, true),
        "signing in again spreads"
    );
}

#[test]
fn a_synced_copy_never_replaces_strictly_newer_sealed_tokens() {
    let (_sb, s) = store();
    let newer = refreshed("a@x.com", "new", "2026-12-05T00:00:00Z");
    let (a, _) = s.save(&newer, None, None, 1).unwrap();
    let stale = Synced {
        auth: refreshed("a@x.com", "old", "2026-12-01T00:00:00Z"),
        rev: 99,
        signed_in: true,
    };
    assert!(s.take_synced(&stale, 2).is_err());
    let kept = s.resolve("1").unwrap();
    assert_eq!(
        (kept.rev, s.sealed(&kept).unwrap().refresh_token()),
        (a.rev, Some("rt-new"))
    );
}
