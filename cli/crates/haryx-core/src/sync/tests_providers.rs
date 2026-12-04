//! Gemini accounts between two machines through the in-memory server.

use super::providers::gemini_store;
use super::remote::Remote;
use super::tests::{Machine, World};
use super::*;
use crate::provider::gemini::{GeminiStore, NewAccount, Vertex};
use crate::switcher::test_support::sample;

fn store(w: &World, m: &Machine) -> GeminiStore {
    gemini_store(&m.ctx(&w.server, &w.objects))
}

fn two_machines() -> (World, Machine, Machine) {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    (w, a, b)
}

#[test]
fn a_key_added_on_one_machine_arrives_on_the_other_with_its_alias() {
    let (w, a, b) = two_machines();
    let key = NewAccount::ApiKey {
        key: "AIzaSyShared0000abcd".into(),
    };
    store(&w, &a).add(key, Some("work"), 1).unwrap();
    w.sync(&a);
    let report = w.sync(&b);
    assert!(
        report
            .changed
            .contains(&KIND_PROVIDER_CREDENTIAL.to_owned()),
        "{report:?}"
    );
    let (on_b, active) = store(&w, &b).list().unwrap();
    assert_eq!(on_b.len(), 1);
    assert_eq!((on_b[0].alias.as_deref(), active), (Some("work"), None));
    let b_store = store(&w, &b);
    assert_eq!(
        b_store.stored_key(&on_b[0]).unwrap(),
        "AIzaSyShared0000abcd"
    );

    // A second pass finds the same account, not a new one.
    w.sync(&b);
    w.sync(&a);
    assert_eq!(store(&w, &a).list().unwrap().0.len(), 1);
    assert_eq!(store(&w, &b).list().unwrap().0.len(), 1);
}

#[test]
fn a_rename_travels_back_and_a_removal_stays_local() {
    let (w, a, b) = two_machines();
    let vertex = NewAccount::Vertex {
        vertex: Vertex {
            project: "proj".into(),
            location: "us-central1".into(),
        },
        key: None,
    };
    store(&w, &a).add(vertex, None, 1).unwrap();
    w.sync(&a);
    w.sync(&b);
    store(&w, &b).set_alias("1", Some("gcp")).unwrap();
    w.sync(&b);
    w.sync(&a);
    assert_eq!(
        store(&w, &a).resolve("1").unwrap().alias.as_deref(),
        Some("gcp")
    );

    store(&w, &a).remove("1").unwrap();
    w.sync(&a);
    w.sync(&b);
    assert_eq!(store(&w, &b).list().unwrap().0.len(), 1, "B keeps it");
    w.sync(&a);
    assert!(
        store(&w, &a).list().unwrap().0.is_empty(),
        "A does not take it back"
    );
}

#[test]
fn the_server_never_sees_the_key_or_which_tool_it_is() {
    let (w, a, _) = two_machines();
    let key = NewAccount::ApiKey {
        key: "AIzaSySecret0000wxyz".into(),
    };
    store(&w, &a).add(key, Some("work"), 1).unwrap();
    w.sync(&a);
    let rows = w.server.list().unwrap();
    let row = rows
        .iter()
        .find(|r| r.kind == KIND_PROVIDER_CREDENTIAL)
        .expect("a provider row");
    assert!(row.key.chars().all(|c| c.is_ascii_hexdigit()));
    for r in &rows {
        assert!(!r.body.contains("AIzaSySecret") && !r.body.contains("gemini"));
    }
    let state = std::fs::read_to_string(state::State::path(a.sw.backup_dir())).unwrap();
    assert!(
        state.contains(KIND_PROVIDER_CREDENTIAL),
        "the row has a base"
    );
    assert!(!state.contains("AIzaSySecret"), "the base keeps a digest");
}

#[test]
fn a_clash_of_aliases_keeps_the_account_and_says_why() {
    let (w, a, b) = two_machines();
    store(&w, &a)
        .add(
            NewAccount::ApiKey {
                key: "key-from-a-1111-padded-00".into(),
            },
            Some("work"),
            1,
        )
        .unwrap();
    store(&w, &b)
        .add(
            NewAccount::ApiKey {
                key: "key-from-b-2222-padded-00".into(),
            },
            Some("work"),
            1,
        )
        .unwrap();
    w.sync(&a);
    let report = w.sync(&b);
    let (on_b, _) = store(&w, &b).list().unwrap();
    assert_eq!(on_b.len(), 2);
    assert!(
        report.skipped.iter().any(|s| s.contains("has that name")),
        "{:?}",
        report.skipped
    );
}

#[test]
fn a_row_this_machine_cannot_take_never_stops_the_rest_of_sync() {
    let (w, a, b) = two_machines();
    let ctx = a.ctx(&w.server, &w.objects);
    let key = require_key(&ctx).unwrap();
    let odd: merge::Values = [
        ("provider", "gemini"),
        ("credential", "vertex"),
        ("project", ""),
        ("location", "us-central1"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), serde_json::Value::String(v.to_owned())))
    .collect();
    write_row(&ctx, &key, KIND_PROVIDER_CREDENTIAL, "abcd", odd, 1, None).unwrap();
    crate::settings::set_setting(a.sw.backup_dir(), "autoswitch.threshold", "90").unwrap();
    w.sync(&a);

    let report = w.sync(&b);
    assert!(
        report.skipped.iter().any(|s| s.contains("not added here")),
        "{:?}",
        report.skipped
    );
    assert!(
        report.changed.contains(&"settings".to_owned()),
        "settings still synced"
    );
    assert!(store(&w, &b).list().unwrap().0.is_empty());
}
