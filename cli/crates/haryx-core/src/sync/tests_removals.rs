//! `remove --everywhere` and the per-machine account list, between machines through the in-memory
//! server.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::antigravity::antigravity_store;
use super::codex::{codex_store, tests_support::RUNNING};
use super::providers::gemini_store;
use super::tests::{Contended, Machine, World};
use super::*;
use crate::provider::codex::store::tests::auth;
use crate::provider::gemini::NewAccount;
use crate::switcher::test_support::sample;

const NOW: i64 = 1_800_000_000;

fn machines<const N: usize>(w: &World) -> [Machine; N] {
    RUNNING.with(|r| r.set(false));
    std::array::from_fn(|_| {
        let m = Machine::new(sample());
        w.unlock(&m);
        m
    })
}

fn sync_at(w: &World, m: &Machine, now: i64) -> Report {
    run(&Context {
        now,
        ..m.ctx(&w.server, &w.objects)
    })
    .unwrap()
}

/// The whole command: the record for the others, then the removal here.
fn remove(w: &World, m: &Machine, provider: &str, num: &str) {
    let ctx = m.ctx(&w.server, &w.objects);
    let key = require_key(&ctx).unwrap();
    let entry = roster::entries(&ctx, &key, &mut Vec::new())
        .unwrap()
        .into_iter()
        .find(|e| e.provider == provider && e.num == num)
        .unwrap();
    remove_everywhere(&ctx, provider, num).unwrap();
    roster::remove(&ctx, &entry).unwrap();
}

fn emails(m: &Machine) -> Vec<String> {
    let mut all: Vec<String> = sources::read_accounts(&m.sw)
        .unwrap()
        .0
        .into_iter()
        .map(|a| a.email)
        .collect();
    all.sort();
    all
}

fn token(m: &Machine, email: &str) {
    m.sw.store_token_account("sk-ant-oat01-some-token", Some(email), None, true)
        .unwrap();
}

fn docs(w: &World, m: &Machine) -> Vec<Document> {
    let key = require_key(&m.ctx(&w.server, &w.objects)).unwrap();
    let rows = w.server.list().unwrap();
    let docs = open_rows(&key, &rows).docs;
    docs.into_values().map(|r| r.doc).collect()
}

#[test]
fn a_claude_account_leaves_every_machine_and_the_server() {
    let w = World::new();
    let [a, b] = machines(&w);
    w.sync(&a);
    w.sync(&b);
    remove(&w, &a, "claude", "1");
    let report = w.sync(&b);
    assert_eq!(report.removed, ["account1@example.com"]);
    assert!(report.changed.contains(&KIND_ACCOUNT.to_owned()));
    for m in [&a, &b] {
        w.sync(m);
        assert_eq!(emails(m), ["account2@example.com"]);
    }
    let left = docs(&w, &a);
    assert!(
        !left
            .iter()
            .any(|d| d.kind == KIND_ACCOUNT && d.values["email"] == "account1@example.com")
    );
    assert!(w.sync(&a).other_machine_accounts.is_empty());
    assert_eq!(w.sync(&b).pushed, 0, "and stays settled");
}

#[test]
fn a_token_account_and_its_token_go_and_come_back_only_when_added_again() {
    let w = World::new();
    let [a, b] = machines(&w);
    token(&a, "ci@example.com");
    w.sync(&a);
    w.sync(&b);
    assert_eq!(emails(&b).len(), 3, "the token arrived");
    remove(&w, &a, "claude", "3");
    w.sync(&b);
    w.sync(&a);
    assert_eq!((emails(&a).len(), emails(&b).len()), (2, 2));
    assert!(docs(&w, &a).iter().all(|d| d.kind != KIND_CREDENTIAL));

    // Its clock is behind the removal, but A already applied it: adding it again counts.
    token(&a, "ci@example.com");
    w.sync(&a);
    w.sync(&b);
    w.sync(&a);
    assert_eq!((emails(&a).len(), emails(&b).len()), (3, 3));
}

#[test]
fn an_account_added_after_the_removal_stays_on_a_machine_that_had_not_synced() {
    let w = World::new();
    let [a, b] = machines(&w);
    let ctx = Context {
        now: 1_700_000_000, // before the account below is added, after the sample accounts
        ..a.ctx(&w.server, &w.objects)
    };
    token(&a, "ci@example.com");
    remove_everywhere(&ctx, "claude", "3").unwrap();
    token(&b, "ci@example.com");
    w.sync(&b);
    assert!(emails(&b).contains(&"ci@example.com".to_owned()));
    assert!(docs(&w, &b).iter().any(|d| d.kind == KIND_CREDENTIAL));
}

#[test]
fn the_same_email_in_another_organization_stays() {
    let roster = json!({
        "activeAccountNumber": 1, "sequence": [1, 2],
        "accounts": {
            "1": {"email": "me@example.com", "uuid": "u", "organizationUuid": "org-1"},
            "2": {"email": "me@example.com", "uuid": "u", "organizationUuid": "org-2"},
        },
    });
    let w = World::new();
    let (a, b) = (Machine::new(roster.clone()), Machine::new(roster));
    w.unlock(&a);
    w.unlock(&b);
    w.sync(&a);
    w.sync(&b);
    remove(&w, &a, "claude", "1");
    w.sync(&b);
    let left = sources::read_accounts(&b.sw).unwrap().0;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].organization_uuid, "org-2");
}

#[test]
fn a_browser_login_and_a_token_of_one_account_go_together() {
    let browser = json!({
        "activeAccountNumber": 1, "sequence": [1],
        "accounts": {"1": {"email": "me@example.com", "uuid": "u", "organizationUuid": "org-1"}},
    });
    let w = World::new();
    let (a, b) = (Machine::new(browser), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    token(&b, "me@example.com");
    w.sync(&b);
    w.sync(&a);
    remove(&w, &a, "claude", "1");
    w.sync(&b);
    assert!(!emails(&b).contains(&"me@example.com".to_owned()));
}

#[test]
fn codex_gemini_and_antigravity_accounts_go_too() {
    let w = World::new();
    let [a, b] = machines(&w);
    let ctx = |m: &'_ Machine| -> (_, _, _) {
        let c = m.ctx(&w.server, &w.objects);
        (codex_store(&c), gemini_store(&c), antigravity_store(&c))
    };
    let agy_sign_in = |m: &Machine| {
        let s = ctx(m).2;
        let dir = s.profile_dir(&s.add(None, 1).unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("antigravity-oauth-token"), "x").unwrap();
        std::fs::write(
            dir.join("cli.log"),
            "I applyAuthResult: email=me@g.co, plan=pro\n",
        )
        .unwrap();
    };
    let (codex, gemini, _) = ctx(&a);
    codex.save(&auth("a@x.com", "a1"), None, None, 1).unwrap();
    let key = NewAccount::ApiKey {
        key: "AIzaSyExampleExampleExample".into(),
    };
    gemini.add(key, None, 1).unwrap();
    agy_sign_in(&a);
    agy_sign_in(&b);
    w.sync(&a);
    w.sync(&b);
    let count = |m: &Machine| {
        let (c, g, y) = ctx(m);
        (
            c.list().unwrap().0.len(),
            g.list().unwrap().0.len(),
            y.list().unwrap().len(),
        )
    };
    assert_eq!(count(&b), (1, 1, 1));
    for tool in ["codex", "gemini", "antigravity"] {
        remove(&w, &a, tool, "1");
    }
    assert_eq!(w.sync(&b).removed.len(), 3);
    w.sync(&a);
    assert_eq!((count(&a), count(&b)), ((0, 0, 0), (0, 0, 0)));
}

#[test]
fn what_an_older_haryx_uploads_again_is_not_imported() {
    let w = World::new();
    let [a, b] = machines(&w);
    token(&a, "ci@example.com");
    w.sync(&a);
    let stale: Vec<Row> = w
        .server
        .list()
        .unwrap()
        .into_iter()
        .filter(|r| r.kind == KIND_CREDENTIAL)
        .collect();
    remove(&w, &a, "claude", "3");
    for row in &stale {
        w.server.insert(&row.kind, &row.key, &row.body).unwrap();
    }
    w.sync(&b);
    assert!(!emails(&b).contains(&"ci@example.com".to_owned()));
    assert!(docs(&w, &b).iter().all(|d| d.kind != KIND_CREDENTIAL));
}

#[test]
fn an_account_that_does_not_sync_changes_nothing() {
    let w = World::new();
    let [a] = machines(&w);
    w.sync(&a);
    let before = w.server.snapshot().len();
    let err = remove_everywhere(&a.ctx(&w.server, &w.objects), "codex", "9").unwrap_err();
    assert_eq!(err.code(), "invalid");
    assert_eq!(w.server.snapshot().len(), before);
}

#[test]
fn each_machine_lists_its_accounts_without_a_token() {
    let w = World::new();
    let [a, b] = machines(&w);
    let secret = "sk-ant-oat01-some-token";
    token(&a, "ci@example.com");
    let codex = codex_store(&a.ctx(&w.server, &w.objects));
    codex
        .save(&auth("a@x.com", "a1"), Some("work"), None, 1)
        .unwrap();
    w.sync(&a);
    w.sync(&b);
    let lists: Vec<Values> = docs(&w, &a)
        .into_iter()
        .filter(|d| d.values.get("provider") == Some(&json!("roster")))
        .map(|d| d.values)
        .collect();
    assert_eq!(lists.len(), 2, "one per machine");
    let machine = crate::machine::machine_id(a.sw.backup_dir());
    let mine = lists
        .iter()
        .find(|v| v["machineId"] == json!(machine))
        .unwrap();
    let accounts = mine["accounts"].as_array().unwrap();
    let of = |p: &str| accounts.iter().filter(|e| e["provider"] == p).count();
    assert_eq!((of("claude"), of("codex")), (3, 1));
    let codex = accounts.iter().find(|e| e["provider"] == "codex").unwrap();
    assert_eq!(
        (&codex["alias"], &codex["email"]),
        (&json!("work"), &json!("a@x.com"))
    );
    let text = serde_json::to_string(&lists).unwrap();
    assert!(!text.contains(secret) && !text.contains("rt-a1"), "{text}");

    // Unchanged: not written again.
    let versions =
        |w: &World| -> Vec<i64> { w.server.snapshot().iter().map(|r| r.version).collect() };
    let before = versions(&w);
    sync_at(&w, &a, NOW + 60);
    assert_eq!(versions(&w).len(), before.len());
    let again = docs(&w, &a)
        .into_iter()
        .find(|d| d.values.get("machineId") == Some(&json!(machine)))
        .unwrap();
    assert_eq!(again.values.get("updatedAt"), mine.get("updatedAt"));
    let _: &Value = &again.values["accounts"];
}

/// Date the Claude account `email` on `m` as added long ago.
fn age(m: &Machine, email: &str) {
    let mut data = m.sw.roster();
    let accounts = data["accounts"].as_object_mut().unwrap();
    let rec = accounts.values_mut().find(|r| r["email"] == email).unwrap();
    rec["added"] = json!("2024-01-01T00:00:00Z");
    rec["tokenSetAt"] = json!(1);
    std::fs::write(m.sw.sequence_file(), json!(data).to_string()).unwrap();
}

#[test]
fn signing_in_again_after_the_removal_keeps_the_account() {
    let w = World::new();
    let [a, b] = machines(&w);
    let earlier = |m: &Machine, provider: &str| {
        let ctx = Context {
            now: 1_700_000_000,
            ..m.ctx(&w.server, &w.objects)
        };
        remove_everywhere(&ctx, provider, if provider == "claude" { "3" } else { "1" }).unwrap();
    };
    for m in [&a, &b] {
        token(m, "ci@example.com");
        age(m, "ci@example.com");
        codex_store(&m.ctx(&w.server, &w.objects))
            .save(&auth("a@x.com", "a1"), None, None, 1)
            .unwrap();
    }
    earlier(&a, "claude");
    earlier(&a, "codex");
    // B still had both, and signs in to them again before it hears of the removal.
    token(&b, "ci@example.com");
    codex_store(&b.ctx(&w.server, &w.objects))
        .save(&auth("a@x.com", "a2"), None, None, NOW)
        .unwrap();
    let report = w.sync(&b);
    assert!(report.removed.is_empty(), "{report:?}");
    assert!(emails(&b).contains(&"ci@example.com".to_owned()));
    let codex = codex_store(&b.ctx(&w.server, &w.objects));
    assert_eq!(codex.list().unwrap().0.len(), 1);
}

#[test]
fn an_antigravity_profile_with_no_email_yet_is_removed_once_it_is_known() {
    let w = World::new();
    let [a, b] = machines(&w);
    let log = "I applyAuthResult: email=me@g.co, plan=pro\n";
    let profile = |m: &Machine, log: &str| {
        let s = antigravity_store(&m.ctx(&w.server, &w.objects));
        let dir = s.profile_dir(&s.add(None, 1).unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("antigravity-oauth-token"), "x").unwrap();
        std::fs::write(dir.join("cli.log"), log).unwrap();
        dir
    };
    profile(&a, log);
    let on_b = profile(&b, "");
    remove(&w, &a, "antigravity", "1");
    w.sync(&b);
    std::fs::write(on_b.join("cli.log"), log).unwrap();
    assert_eq!(w.sync(&b).removed, ["me@g.co"]);
}

#[test]
fn a_slot_that_changed_hands_is_not_removed() {
    let w = World::new();
    let [a] = machines(&w);
    assert!(a.sw.forget_slot("1", "someone-else@example.com").is_err());
    assert_eq!(emails(&a).len(), 2);
}

#[test]
fn a_sync_that_starts_over_still_reports_what_it_removed() {
    let w = World::new();
    let [a, b] = machines(&w);
    w.sync(&a);
    w.sync(&b);
    remove(&w, &a, "claude", "1");
    b.sw.set_alias("2", "mine").unwrap();
    let contended = Contended {
        inner: &w.server,
        raced: AtomicBool::new(false),
    };
    let report = run(&b.ctx(&contended, &w.objects)).unwrap();
    assert!(contended.raced.load(Ordering::SeqCst), "it lost once");
    assert_eq!(report.removed, ["account1@example.com"]);
}
