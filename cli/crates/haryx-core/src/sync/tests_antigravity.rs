//! Antigravity account names between two machines through the in-memory server.

use super::antigravity::antigravity_store;
use super::tests::{Machine, World};
use super::*;
use crate::provider::antigravity::AntigravityStore;
use crate::switcher::test_support::sample;

const TOKEN: &str = "ya29.secret-token-contents";

fn store(w: &World, m: &Machine) -> AntigravityStore {
    antigravity_store(&m.ctx(&w.server, &w.objects))
}

fn two_machines() -> (World, Machine, Machine) {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    (w, a, b)
}

/// A registered account signed in as `email` (token file plus the log line agy writes); `None`
/// leaves the log without an email.
fn account(w: &World, m: &Machine, alias: Option<&str>, email: Option<&str>) -> i64 {
    let s = store(w, m);
    let acc = s.add(alias, 1).unwrap();
    let dir = s.profile_dir(&acc);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("antigravity-oauth-token"), TOKEN).unwrap();
    if let Some(email) = email {
        let line = format!("I applyAuthResult: email={email}, plan=pro\n");
        std::fs::write(dir.join("cli.log"), line).unwrap();
    }
    acc.num
}

fn alias_of(w: &World, m: &Machine, num: i64) -> Option<String> {
    store(w, m).resolve(&num.to_string()).unwrap().alias
}

#[test]
fn a_rename_arrives_on_a_machine_signed_in_to_the_same_email() {
    let (w, a, b) = two_machines();
    let na = account(&w, &a, None, Some("Me@Example.com"));
    let nb = account(&w, &b, None, Some("me@example.com"));
    w.sync(&a);
    w.sync(&b);
    store(&w, &a)
        .set_alias(&na.to_string(), Some("work"))
        .unwrap();
    w.sync(&a);
    let report = w.sync(&b);
    assert!(
        report.changed.contains(&KIND_PROVIDER_ACCOUNT.to_owned()),
        "{report:?}"
    );
    assert_eq!(alias_of(&w, &b, nb).as_deref(), Some("work"));
    w.sync(&a);
    assert_eq!(alias_of(&w, &a, na).as_deref(), Some("work"));
}

#[test]
fn a_machine_without_that_email_creates_nothing() {
    let (w, a, b) = two_machines();
    account(&w, &a, Some("work"), Some("me@example.com"));
    let other = account(&w, &b, None, Some("else@example.com"));
    w.sync(&a);
    w.sync(&b);
    assert_eq!(store(&w, &b).list().unwrap().len(), 1);
    assert_eq!(alias_of(&w, &b, other), None);

    let empty = Machine::new(sample());
    w.unlock(&empty);
    w.sync(&empty);
    assert!(store(&w, &empty).list().unwrap().is_empty());
}

#[test]
fn no_row_carries_the_token_file() {
    let (w, a, _) = two_machines();
    account(&w, &a, Some("work"), Some("me@example.com"));
    w.sync(&a);
    let rows = w.server.list().unwrap();
    let row = rows
        .iter()
        .find(|r| r.kind == KIND_PROVIDER_ACCOUNT)
        .expect("a provider-account row");
    assert!(row.key.chars().all(|c| c.is_ascii_hexdigit()));
    for r in &rows {
        assert!(!r.body.contains(TOKEN) && !r.body.contains("me@example.com"));
        assert!(!r.body.contains("antigravity"));
    }
}

#[test]
fn a_name_another_account_here_has_is_reported_as_skipped() {
    let (w, a, b) = two_machines();
    let na = account(&w, &a, None, Some("me@example.com"));
    let nb = account(&w, &b, None, Some("me@example.com"));
    let taken = account(&w, &b, Some("work"), Some("other@example.com"));
    w.sync(&a);
    w.sync(&b);
    store(&w, &a)
        .set_alias(&na.to_string(), Some("work"))
        .unwrap();
    w.sync(&a);
    let report = w.sync(&b);
    assert_eq!(alias_of(&w, &b, nb), None);
    assert_eq!(alias_of(&w, &b, taken).as_deref(), Some("work"));
    assert!(
        report.skipped.iter().any(|s| s.contains("has that name")),
        "{:?}",
        report.skipped
    );
}

#[test]
fn two_profiles_with_one_email_do_not_loop_and_the_lowest_number_wins() {
    let (w, a, _) = two_machines();
    let first = account(&w, &a, Some("one"), Some("me@example.com"));
    account(&w, &a, Some("two"), Some("ME@example.com"));
    let report = w.sync(&a);
    assert!(
        report.skipped.iter().any(|s| s.contains("another profile")),
        "{:?}",
        report.skipped
    );
    let rows = w
        .server
        .list()
        .unwrap()
        .into_iter()
        .filter(|r| r.kind == KIND_PROVIDER_ACCOUNT)
        .count();
    assert_eq!(rows, 2, "the account, and this machine's list");
    w.sync(&a);
    assert_eq!(alias_of(&w, &a, first).as_deref(), Some("one"));
}

#[test]
fn a_profile_with_no_email_yields_no_row() {
    let (w, a, _) = two_machines();
    account(&w, &a, Some("work"), None);
    w.sync(&a);
    let rows = w.server.list().unwrap();
    let rows = rows.iter().filter(|r| r.kind == KIND_PROVIDER_ACCOUNT);
    assert_eq!(rows.count(), 1, "only this machine's list");
}
