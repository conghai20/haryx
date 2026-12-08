//! Codex slots between two machines through the in-memory server: the `rev` rule, the refresh
//! lease, captured rotations, the signed-out spread and the live install guard.

use serde_json::Value;

use super::codex::{codex_store, resolve, tests_support::RUNNING};
use super::merge::Values;
use super::tests::{Machine, World};
use super::*;
use crate::provider::codex::lease::{self, LEASE_TTL_S, RENEW_BELOW_S};
use crate::provider::codex::store::tests::auth;
use crate::provider::codex::{AuthJson, CodexStore, switch};
use crate::switcher::test_support::sample;

const NOW: i64 = 1_800_000_000;

fn store(w: &World, m: &Machine) -> CodexStore {
    codex_store(&m.ctx(&w.server, &w.objects))
}

fn sync_at(w: &World, m: &Machine, now: i64) -> Report {
    run(&Context {
        now,
        ..m.ctx(&w.server, &w.objects)
    })
    .unwrap()
}

fn two_machines() -> (World, Machine, Machine) {
    RUNNING.with(|r| r.set(false));
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    (w, a, b)
}

/// `email`'s sign-in with token values `tag`, refreshed at `iso`.
fn signed(email: &str, tag: &str, iso: &str) -> AuthJson {
    let mut v: Value = serde_json::from_str(&auth(email, tag).to_compact()).unwrap();
    v["last_refresh"] = Value::String(iso.into());
    AuthJson::parse(&v.to_string()).unwrap()
}

fn refresh_token(s: &CodexStore, target: &str) -> String {
    let account = s.resolve(target).unwrap();
    s.sealed(&account)
        .unwrap()
        .refresh_token()
        .unwrap()
        .to_owned()
}

fn live_refresh_token(s: &CodexStore) -> Option<String> {
    let live = s.live().unwrap().read().unwrap()?;
    live.refresh_token().map(str::to_owned)
}

/// Account a@x.com ("home") on both machines, synced once each way.
fn shared_account() -> (World, Machine, Machine) {
    let (w, a, b) = two_machines();
    let first = signed("a@x.com", "a1", "2026-12-01T00:00:00Z");
    store(&w, &a).save(&first, Some("home"), None, 1).unwrap();
    w.sync(&a);
    w.sync(&b);
    (w, a, b)
}

#[test]
fn a_sign_in_added_on_one_machine_arrives_on_the_other() {
    let (w, a, b) = shared_account();
    let (on_b, active) = store(&w, &b).list().unwrap();
    assert_eq!(on_b.len(), 1);
    assert_eq!(active, None, "a synced slot is not made active");
    let on_a = store(&w, &a).resolve("home").unwrap();
    assert_eq!(
        (on_b[0].alias.as_deref(), on_b[0].email.as_deref()),
        (Some("home"), Some("a@x.com"))
    );
    assert_eq!((on_b[0].rev, on_b[0].signed_in), (on_a.rev, true));
    assert_eq!(refresh_token(&store(&w, &b), "home"), "rt-a1");

    // A second pass finds the same account, not a new one.
    w.sync(&b);
    w.sync(&a);
    assert_eq!(store(&w, &a).list().unwrap().0.len(), 1);
    assert_eq!(store(&w, &b).list().unwrap().0.len(), 1);
}

#[test]
fn the_server_never_sees_a_token_in_the_clear() {
    let (w, _a, _b) = shared_account();
    for row in w.server.list().unwrap() {
        assert!(!row.body.contains("rt-a1"), "{}", row.kind);
        assert!(!row.body.contains("a@x.com"), "{}", row.kind);
    }
}

#[test]
fn the_later_refresh_wins_even_against_a_higher_rev() {
    let (w, a, b) = shared_account();
    // A refreshes once, later; B rotates twice (rev + 2) to an older refresh.
    let rotate = |m: &Machine, tag: &str, iso: &str| {
        let s = store(&w, m);
        let num = s.resolve("home").unwrap().num;
        s.store_rotation(num, &signed("a@x.com", tag, iso)).unwrap()
    };
    let on_a = rotate(&a, "a-late", "2026-12-03T00:00:00Z");
    rotate(&b, "b-1", "2026-12-02T00:00:00Z");
    let on_b = rotate(&b, "b-2", "2026-12-02T01:00:00Z");
    assert!(on_b.rev > on_a.rev);
    w.sync(&b);
    w.sync(&a);
    w.sync(&b);
    assert_eq!(refresh_token(&store(&w, &a), "home"), "rt-a-late");
    assert_eq!(refresh_token(&store(&w, &b), "home"), "rt-a-late");
}

#[test]
fn the_higher_rev_settles_copies_of_the_same_age() {
    let (w, a, b) = shared_account();
    // A refreshes (rev + 1) to tokens of the same age as the shared copy.
    let num = store(&w, &a).resolve("home").unwrap().num;
    let rotated = signed("a@x.com", "a2", "2026-12-01T00:00:00Z");
    let on_a = store(&w, &a).store_rotation(num, &rotated).unwrap();
    w.sync(&a);
    // B renames the slot afterwards, at the same old rev: its alias goes through, its sign-in not.
    store(&w, &b).set_alias("home", Some("main")).unwrap();
    sync_at(&w, &b, NOW + 10);
    let b_store = store(&w, &b);
    assert_eq!(refresh_token(&b_store, "main"), "rt-a2");
    assert_eq!(b_store.resolve("main").unwrap().rev, on_a.rev);
    w.sync(&a);
    assert_eq!(refresh_token(&store(&w, &a), "main"), "rt-a2");
}

#[test]
fn saving_the_same_sign_in_again_publishes_nothing_new() {
    let (w, a, b) = shared_account();
    let before = store(&w, &b).resolve("home").unwrap().rev;
    let same = signed("a@x.com", "a1", "2026-12-01T00:00:00Z");
    store(&w, &b).save(&same, None, None, 5).unwrap();
    w.sync(&b);
    w.sync(&a);
    assert_eq!(store(&w, &a).resolve("home").unwrap().rev, before);
}

#[test]
fn the_same_rev_is_settled_by_the_later_refresh() {
    let (w, a, b) = shared_account();
    let rotate = |m: &Machine, tag: &str, iso: &str| {
        let s = store(&w, m);
        let num = s.resolve("home").unwrap().num;
        s.store_rotation(num, &signed("a@x.com", tag, iso)).unwrap()
    };
    let on_a = rotate(&a, "a-late", "2026-12-03T00:00:00Z");
    let on_b = rotate(&b, "b-early", "2026-12-02T00:00:00Z");
    assert_eq!(on_a.rev, on_b.rev);
    // B goes first, but A's later refresh wins once A syncs, and B then takes it.
    w.sync(&b);
    w.sync(&a);
    w.sync(&b);
    assert_eq!(refresh_token(&store(&w, &a), "home"), "rt-a-late");
    assert_eq!(refresh_token(&store(&w, &b), "home"), "rt-a-late");
}

#[test]
fn the_first_machine_holds_the_refresh_lease_and_the_other_waits() {
    let (w, a, b) = shared_account();
    let (sa, sb) = (store(&w, &a), store(&w, &b));
    let (on_a, on_b) = (sa.resolve("home").unwrap(), sb.resolve("home").unwrap());
    assert!(lease::read(&sa)[&on_a.identity_key()].mine);
    assert!(!lease::read(&sb)[&on_b.identity_key()].mine);
    assert!(lease::may_refresh(&sa, &on_a, NOW));
    assert!(
        !lease::may_refresh(&sb, &on_b, NOW),
        "B never refreshes A's lease"
    );

    // Still held: B's later syncs keep it A's.
    sync_at(&w, &b, NOW + LEASE_TTL_S - 1);
    assert!(!lease::read(&sb)[&on_b.identity_key()].mine);

    // A stops syncing; once its lease lapses, B claims it, and A then sees B's.
    sync_at(&w, &b, NOW + LEASE_TTL_S + 1);
    assert!(lease::read(&sb)[&on_b.identity_key()].mine);
    sync_at(&w, &a, NOW + LEASE_TTL_S + 2);
    assert!(!lease::read(&sa)[&on_a.identity_key()].mine);
    assert!(!lease::may_refresh(&sa, &on_a, NOW + LEASE_TTL_S + 2));
}

#[test]
fn a_lease_claimed_only_locally_never_allows_a_refresh() {
    let (w, a, b) = two_machines();
    // The same account signed in on both machines before either synced.
    let first = signed("a@x.com", "a1", "2026-12-01T00:00:00Z");
    store(&w, &a).save(&first, Some("home"), None, 1).unwrap();
    store(&w, &b).save(&first, Some("home"), None, 1).unwrap();
    // B gets in first and holds the lease on the server.
    w.sync(&b);
    let (sa, sb) = (store(&w, &a), store(&w, &b));
    let on_b = sb.resolve("home").unwrap();
    assert!(lease::read(&sb)[&on_b.identity_key()].confirmed);
    assert!(lease::may_refresh(&sb, &on_b, NOW));
    // A claims locally while its sync is in flight: that claim allows nothing.
    let on_a = sa.resolve("home").unwrap();
    let claim = lease::Lease {
        by: crate::machine::machine_id(a.sw.backup_dir()),
        mine: true,
        until: NOW + LEASE_TTL_S,
        confirmed: false,
    };
    lease::record(&sa, &on_a.identity_key(), Some(claim)).unwrap();
    assert!(!lease::may_refresh(&sa, &on_a, NOW));
    // The server answers with B's lease.
    w.sync(&a);
    let held = &lease::read(&sa)[&on_a.identity_key()];
    assert!(!held.mine && held.confirmed);
    assert!(!lease::may_refresh(&sa, &on_a, NOW));
}

#[test]
fn a_live_lease_survives_a_claim_and_a_lapsed_or_own_one_is_renewed() {
    let row = |by: &str, until: i64| -> Values {
        serde_json::from_value(serde_json::json!({
            "provider": "codex", "credential": "chatgpt", "token": "t", "rev": 3,
            "leaseBy": by, "leaseUntil": until,
        }))
        .unwrap()
    };
    let lease_of = |v: &Values| (v["leaseBy"].clone(), v["leaseUntil"].as_i64().unwrap());
    let mine = row("me", NOW + LEASE_TTL_S);

    // Another machine's live lease: kept on both sides, whatever this machine claimed.
    let (l, t) = resolve(&mine, &row("other", NOW + 60), "me", NOW);
    assert_eq!(lease_of(&l), ("other".into(), NOW + 60));
    assert_eq!(lease_of(&l), lease_of(&t));
    // Lapsed: claimed.
    let (l, _) = resolve(&mine, &row("other", NOW), "me", NOW);
    assert_eq!(lease_of(&l), ("me".into(), NOW + LEASE_TTL_S));
    // Own, with time left: left as is (no write); with less than half left: renewed.
    let until = NOW + RENEW_BELOW_S + 5;
    let (l, t) = resolve(&mine, &row("me", until), "me", NOW);
    assert_eq!(
        (lease_of(&l), lease_of(&t).1),
        (("me".into(), until), until)
    );
    let (l, _) = resolve(&mine, &row("me", NOW + 5), "me", NOW);
    assert_eq!(lease_of(&l).1, NOW + LEASE_TTL_S);
}

#[test]
fn signed_out_spreads_and_signing_in_again_fixes_every_machine() {
    let (w, a, b) = shared_account();
    let num = store(&w, &a).resolve("home").unwrap().num;
    store(&w, &a).set_signed_in(num, false).unwrap();
    w.sync(&a);
    w.sync(&b);
    assert!(!store(&w, &b).resolve("home").unwrap().signed_in);

    let again = signed("a@x.com", "a3", "2026-12-04T00:00:00Z");
    store(&w, &a).save(&again, None, Some(num), 2).unwrap();
    w.sync(&a);
    w.sync(&b);
    let on_b = store(&w, &b).resolve("home").unwrap();
    assert!(on_b.signed_in);
    assert_eq!(refresh_token(&store(&w, &b), "home"), "rt-a3");
}

/// The account active and live on B, then rotated (refreshed) on A and synced to the server.
fn rotated_while_live_on_b() -> (World, Machine, Machine) {
    let (w, a, b) = shared_account();
    switch::switch(&store(&w, &b), "home", 10).unwrap();
    let s = store(&w, &a);
    let num = s.resolve("home").unwrap().num;
    s.store_rotation(num, &signed("a@x.com", "a2", "2026-12-02T00:00:00Z"))
        .unwrap();
    w.sync(&a);
    (w, a, b)
}

#[test]
fn a_newer_sign_in_for_the_active_slot_goes_into_the_live_codex() {
    let (w, _a, b) = rotated_while_live_on_b();
    w.sync(&b);
    let sb = store(&w, &b);
    assert_eq!(refresh_token(&sb, "home"), "rt-a2");
    assert_eq!(live_refresh_token(&sb).as_deref(), Some("rt-a2"));
}

#[test]
fn the_live_codex_is_left_alone_while_it_runs_and_updated_once_it_stops() {
    let (w, _a, b) = rotated_while_live_on_b();
    RUNNING.with(|r| r.set(true));
    w.sync(&b);
    let sb = store(&w, &b);
    assert_eq!(refresh_token(&sb, "home"), "rt-a2", "the slot takes it");
    assert_eq!(live_refresh_token(&sb).as_deref(), Some("rt-a1"));
    RUNNING.with(|r| r.set(false));
    w.sync(&b);
    assert_eq!(live_refresh_token(&sb).as_deref(), Some("rt-a2"));
}

#[test]
fn the_live_codex_signed_in_as_someone_else_is_not_replaced() {
    let (w, _a, b) = rotated_while_live_on_b();
    let sb = store(&w, &b);
    let other = signed("z@x.com", "z1", "2026-12-01T00:00:00Z");
    sb.live().unwrap().write(&other).unwrap();
    w.sync(&b);
    assert_eq!(refresh_token(&sb, "home"), "rt-a2");
    assert_eq!(live_refresh_token(&sb).as_deref(), Some("rt-z1"));
}

#[test]
fn tokens_the_live_codex_rotated_are_captured_and_published() {
    let (w, a, b) = shared_account();
    let sb = store(&w, &b);
    switch::switch(&sb, "home", 10).unwrap();
    let before = sb.resolve("home").unwrap().rev;
    // Codex on B refreshed its own sign-in.
    let rotated = signed("a@x.com", "b-live", "2026-12-05T00:00:00Z");
    sb.live().unwrap().write(&rotated).unwrap();
    w.sync(&b);
    assert_eq!(sb.resolve("home").unwrap().rev, before + 1);
    w.sync(&a);
    let sa = store(&w, &a);
    assert_eq!(refresh_token(&sa, "home"), "rt-b-live");
    assert_eq!(sa.resolve("home").unwrap().rev, before + 1);
}

#[test]
fn an_api_key_slot_syncs_without_a_lease() {
    let (w, a, b) = two_machines();
    let key = AuthJson::api_key("sk-proj-shared000000000000abcd").unwrap();
    store(&w, &a).save(&key, Some("billing"), None, 1).unwrap();
    w.sync(&a);
    w.sync(&b);
    let sb = store(&w, &b);
    let on_b = sb.resolve("billing").unwrap();
    assert_eq!(
        sb.sealed(&on_b).unwrap().openai_api_key(),
        Some("sk-proj-shared000000000000abcd")
    );
    assert!(lease::read(&sb).is_empty());
}
