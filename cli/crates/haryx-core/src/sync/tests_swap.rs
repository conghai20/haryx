//! Grok, Copilot and Zed slots between two machines through the in-memory server: arrival, the
//! `rev` rule, the later refresh, the refresh lease (and the live machine taking it), the live
//! install guard, and what `remove` leaves on the server.

use serde_json::{Value, json};

use super::swap::tools::RUNNING;
use super::swap::{SwapSide, swap_sides};
use super::tests::{Machine, World};
use super::*;
use crate::provider::Provider;
use crate::provider::lease::{self, LEASE_TTL_S};
use crate::provider::swap::grok::CLIENT_ID;
use crate::provider::swap::{Credential, Identity, Secret, SwapStore, synced};
use crate::switcher::test_support::sample;

const NOW: i64 = 1_800_000_000;

fn side(w: &World, m: &Machine, provider: Provider) -> SwapSide {
    swap_sides(&m.ctx(&w.server, &w.objects), &mut Vec::new())
        .into_iter()
        .find(|s| s.store.provider() == provider)
        .unwrap()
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

/// A Grok OAuth sign-in of user `u-1` with refresh token `rt`, expiring at `expires`.
fn grok_sign_in(rt: &str, expires: i64) -> Secret {
    Secret::new(
        json!({
            "key": format!("access-{rt}"),
            "auth_mode": "oidc",
            "create_time": "2026-12-01T00:00:00Z",
            "user_id": "u-1",
            "email": "grok@example.com",
            "refresh_token": rt,
            "expires_at": jiff::Timestamp::from_second(expires).unwrap().to_string(),
            "oidc_client_id": CLIENT_ID,
            "team_id": "t-1",
        })
        .to_string(),
    )
}

fn save_grok(side: &SwapSide, rt: &str, expires: i64) -> i64 {
    let secret = grok_sign_in(rt, expires);
    let identity = side.tool.identity(&secret).unwrap();
    side.store
        .save(&secret, &identity, None, None, 1)
        .unwrap()
        .0
        .num
}

fn refresh_token(store: &SwapStore) -> String {
    let account = store.find("1").unwrap();
    let v: Value = serde_json::from_str(store.sealed(&account).unwrap().expose()).unwrap();
    v["refresh_token"].as_str().unwrap().to_owned()
}

/// Grok account u-1 on both machines, synced once each way.
fn shared_grok() -> (World, Machine, Machine) {
    let (w, a, b) = two_machines();
    save_grok(&side(&w, &a, Provider::Grok), "rt-1", NOW + 3600);
    w.sync(&a);
    w.sync(&b);
    (w, a, b)
}

fn static_identity(login: &str) -> Identity {
    Identity {
        key: format!("github.com:{login}"),
        email: Some(login.to_owned()),
        plan: None,
        credential: Credential::Oauth,
        key_hint: None,
    }
}

#[test]
fn a_grok_sign_in_arrives_on_the_other_machine_and_the_server_sees_no_token() {
    let (w, _a, b) = shared_grok();
    let on_b = side(&w, &b, Provider::Grok);
    let (accounts, active) = on_b.store.list().unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].email.as_deref(), Some("grok@example.com"));
    assert_eq!(active, None, "a synced account is parked");
    assert_eq!(refresh_token(&on_b.store), "rt-1");
    for row in w.server.list().unwrap() {
        assert!(!row.body.contains("rt-1"), "{}", row.kind);
        assert!(!row.body.contains("grok@example.com"), "{}", row.kind);
    }
}

#[test]
fn only_the_lease_holder_refreshes_a_parked_grok_account() {
    let (w, a, b) = shared_grok();
    let (sa, sb) = (side(&w, &a, Provider::Grok), side(&w, &b, Provider::Grok));
    let (on_a, on_b) = (sa.store.find("1").unwrap(), sb.store.find("1").unwrap());
    assert!(lease::may_refresh(&sa.store, &on_a, NOW));
    assert!(!lease::may_refresh(&sb.store, &on_b, NOW), "B waits");
    // A stops syncing; once its lease lapses B claims it, and A then sees B's.
    sync_at(&w, &b, NOW + LEASE_TTL_S + 1);
    assert!(lease::may_refresh(&sb.store, &on_b, NOW + LEASE_TTL_S + 1));
    sync_at(&w, &a, NOW + LEASE_TTL_S + 2);
    assert!(!lease::may_refresh(&sa.store, &on_a, NOW + LEASE_TTL_S + 2));
}

#[test]
fn the_machine_using_the_account_live_takes_the_lease() {
    let (w, a, b) = shared_grok();
    let (sa, sb) = (side(&w, &a, Provider::Grok), side(&w, &b, Provider::Grok));
    // A holds the lease with the account parked; B makes it its live sign-in.
    sb.store.set_active(Some(1)).unwrap();
    sync_at(&w, &b, NOW + 10);
    sync_at(&w, &a, NOW + 20);
    let on_a = sa.store.find("1").unwrap();
    assert!(
        !lease::may_refresh(&sa.store, &on_a, NOW + 20),
        "A no longer refreshes what B's Grok refreshes itself"
    );
    assert!(lease::read(&sb.store)["u-1"].mine);
}

#[test]
fn the_later_refresh_wins_and_goes_live_where_the_account_is_active() {
    let (w, a, b) = shared_grok();
    let (sa, sb) = (side(&w, &a, Provider::Grok), side(&w, &b, Provider::Grok));
    // B uses it live (an older copy); A refreshes the parked copy.
    sb.store.set_active(Some(1)).unwrap();
    sb.tool
        .write_live(&grok_sign_in("rt-1", NOW + 3600))
        .unwrap();
    save_grok(&sa, "rt-2", NOW + 7200);
    w.sync(&a);
    RUNNING.with(|r| r.set(true));
    w.sync(&b);
    assert_eq!(refresh_token(&sb.store), "rt-2", "taken into the slot");
    let live = |s: &SwapSide| -> String {
        let v: Value = serde_json::from_str(s.tool.read_live().unwrap().unwrap().expose()).unwrap();
        v["refresh_token"].as_str().unwrap().to_owned()
    };
    assert_eq!(live(&sb), "rt-1", "Grok runs: the live copy waits");
    assert_eq!(synced::pending(sb.swap()), Some(1));
    RUNNING.with(|r| r.set(false));
    w.sync(&b);
    assert_eq!(live(&sb), "rt-2", "installed once Grok closed");
    assert_eq!(refresh_token(&sa.store), "rt-2");
}

#[test]
fn copilot_and_zed_rows_go_by_rev_and_carry_their_alias() {
    let (w, a, b) = two_machines();
    let ca = side(&w, &a, Provider::Copilot);
    let id = static_identity("octocat");
    ca.store
        .save(&Secret::new("gho-one"), &id, Some("work"), None, 1)
        .unwrap();
    let za = side(&w, &a, Provider::Zed);
    let zid = Identity {
        key: "zed:42".into(),
        email: Some("42".into()),
        ..static_identity("x")
    };
    za.store
        .save(&Secret::new("zed-one"), &zid, None, None, 1)
        .unwrap();
    w.sync(&a);
    w.sync(&b);
    let cb = side(&w, &b, Provider::Copilot);
    let on_b = cb.store.find("work").unwrap();
    assert_eq!(on_b.email.as_deref(), Some("octocat"));
    assert_eq!(cb.store.sealed(&on_b).unwrap().expose(), "gho-one");
    let zb = side(&w, &b, Provider::Zed);
    assert_eq!(zb.store.find("1").unwrap().identity, "zed:42");
    assert!(
        lease::read(&cb.store).is_empty(),
        "static tokens have no lease"
    );

    // B signs in again (rev + 1): A takes it.
    cb.store
        .save(&Secret::new("gho-two"), &id, None, Some(on_b.num), 1)
        .unwrap();
    w.sync(&b);
    w.sync(&a);
    let on_a = ca.store.find("work").unwrap();
    assert_eq!(ca.store.sealed(&on_a).unwrap().expose(), "gho-two");
}

#[test]
fn a_removed_account_stays_removed_here_and_its_row_stays_on_the_server() {
    let (w, a, b) = two_machines();
    let ca = side(&w, &a, Provider::Copilot);
    ca.store
        .save(
            &Secret::new("gho-one"),
            &static_identity("octocat"),
            None,
            None,
            1,
        )
        .unwrap();
    w.sync(&a);
    w.sync(&b);
    ca.store.remove("1").unwrap();
    w.sync(&a);
    w.sync(&b);
    assert!(ca.store.list().unwrap().0.is_empty(), "not brought back");
    let cb = side(&w, &b, Provider::Copilot);
    assert_eq!(
        cb.store.list().unwrap().0.len(),
        1,
        "the other machine keeps it"
    );
    let rows = w.server.list().unwrap();
    assert!(rows.iter().any(|r| r.kind == KIND_PROVIDER_CREDENTIAL));
}

#[test]
fn the_server_sees_no_field_of_a_swap_row_in_the_clear() {
    let (w, a, _b) = two_machines();
    let ca = side(&w, &a, Provider::Copilot);
    let id = Identity {
        key: "github.com:octo-secret-login".into(),
        email: Some("octo-secret@example.com".into()),
        plan: Some("copilot-plan-secret".into()),
        credential: Credential::ApiKey,
        key_hint: Some("hint-secret".into()),
    };
    ca.store
        .save(
            &Secret::new("gho-secret-token"),
            &id,
            Some("alias-secret"),
            None,
            1,
        )
        .unwrap();
    w.sync(&a);
    let rows = w.server.list().unwrap();
    assert!(rows.iter().any(|r| r.kind == KIND_PROVIDER_CREDENTIAL));
    for row in rows {
        let seen = format!("{} {} {}", row.kind, row.key, row.body);
        for clear in [
            "octo-secret",
            "copilot-plan-secret",
            "hint-secret",
            "alias-secret",
            "gho-secret-token",
            "copilot",
            "github.com",
        ] {
            assert!(!seen.contains(clear), "{} carries {clear}", row.kind);
        }
    }
}
