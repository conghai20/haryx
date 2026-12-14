//! The swap slots against a sandboxed store root and an in-memory keychain.

use crate::provider::swap::fake::{FakeTool, seed, store};
use crate::provider::swap::store::Saved;
use crate::provider::swap::tool::{Secret, Tool};

#[test]
fn saving_the_same_identity_updates_its_slot_and_bumps_rev() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    let a = Secret::new("alice:t1");
    let id = tool.identity(&a).unwrap();
    let (first, saved) = s.save(&a, &id, Some("home"), None, 10).unwrap();
    assert_eq!((first.num, saved), (1, Saved::Added));
    let b = Secret::new("alice:t2");
    let (again, saved) = s.save(&b, &id, None, None, 11).unwrap();
    assert_eq!((again.num, saved), (1, Saved::Updated));
    assert_eq!(again.alias.as_deref(), Some("home"));
    assert!(again.rev > first.rev);
    assert_eq!(s.sealed(&again).unwrap(), b);
}

#[test]
fn the_registry_holds_no_secret() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    seed(&s, &tool, "alice:very-secret-token");
    let text = std::fs::read_to_string(s.root().join("accounts.json")).unwrap();
    assert!(!text.contains("very-secret-token"));
    assert!(text.contains("id-alice"));
}

#[test]
fn login_into_a_slot_must_be_the_same_account() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    let num = seed(&s, &tool, "alice:t1");
    let bob = Secret::new("bob:t1");
    let id = tool.identity(&bob).unwrap();
    assert!(s.save(&bob, &id, None, Some(num), 5).is_err());
    let again = Secret::new("alice:t2");
    let id = tool.identity(&again).unwrap();
    assert_eq!(s.save(&again, &id, None, Some(num), 5).unwrap().0.num, num);
}

#[test]
fn capture_keeps_a_rotated_sign_in_and_refuses_another_account() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    let num = seed(&s, &tool, "alice:t1");
    let same = Secret::new("alice:t1");
    let id = tool.identity(&same).unwrap();
    assert!(!s.capture(num, &same, &id).unwrap());
    let rotated = Secret::new("alice:t2");
    assert!(s.capture(num, &rotated, &id).unwrap());
    assert_eq!(s.sealed(&s.find("1").unwrap()).unwrap(), rotated);
    let bob = Secret::new("bob:t1");
    assert!(s.capture(num, &bob, &tool.identity(&bob).unwrap()).is_err());
}

#[test]
fn aliases_find_slots_and_must_be_unique() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    seed(&s, &tool, "alice:t");
    seed(&s, &tool, "bob:t");
    s.set_alias("2", Some("work")).unwrap();
    assert_eq!(s.find("work").unwrap().num, 2);
    assert!(s.set_alias("1", Some("work")).is_err());
    assert!(s.set_alias("1", Some("7")).is_err());
    assert!(s.find("nobody").is_err());
}

#[test]
fn remove_drops_the_slot_its_seal_and_the_active_mark() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    seed(&s, &tool, "alice:t");
    let account = s.find("1").unwrap();
    s.set_active(Some(1)).unwrap();
    s.remove("1").unwrap();
    assert_eq!(s.list().unwrap(), (vec![], None));
    assert!(s.sealed(&account).is_err());
    // A new account never inherits the removed one's number's seal.
    let num = seed(&s, &tool, "bob:t");
    assert_eq!(
        s.sealed(&s.find(&num.to_string()).unwrap())
            .unwrap()
            .expose(),
        "bob:t"
    );
}

#[test]
fn signed_in_changes_bump_rev_and_the_switch_log_reads_back() {
    let (_sb, s) = store();
    let tool = FakeTool::new(None);
    seed(&s, &tool, "alice:t");
    let rev = s.find("1").unwrap().rev;
    s.set_signed_in(1, false).unwrap();
    s.set_signed_in(1, false).unwrap();
    let after = s.find("1").unwrap();
    assert!(!after.signed_in);
    assert_eq!(after.rev, rev + 1);
    s.log_switch(100, 1).unwrap();
    s.log_switch(200, 2).unwrap();
    assert_eq!(s.switches(), vec![(100, 1), (200, 2)]);
}
