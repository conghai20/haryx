//! Refresh against a local stub: sealed-first, permanent errors, never the active slot.

use super::*;
use crate::oauth::tests::stub::{Reply, Stub};
use crate::provider::codex::auth::tests::{chatgpt_auth, jwt};
use crate::provider::codex::store::tests::store;

const NOW: i64 = 1_900_000_000;

fn endpoints(stub: &Stub) -> Endpoints {
    Endpoints {
        auth: stub.base().into(),
        chatgpt: stub.base().into(),
    }
}

/// A sign-in whose access token expires at `exp`.
fn expiring(email: &str, exp: i64) -> AuthJson {
    let id = email.split('@').next().unwrap();
    let mut v: Value = serde_json::from_str(&chatgpt_auth(
        email,
        &format!("acct-{id}"),
        &format!("user-{id}"),
        "1",
    ))
    .unwrap();
    v["tokens"]["access_token"] = Value::String(jwt(&json!({"exp": exp})));
    v["last_refresh"] = Value::String("2030-03-17T00:00:00Z".into());
    AuthJson::parse(&v.to_string()).unwrap()
}

#[test]
fn codex_refresh_rules() {
    let fresh = expiring("a@x.com", NOW + 3600);
    assert!(!needs_refresh(&fresh, NOW - 86_400));
    assert!(
        needs_refresh(&fresh, NOW + 3600 - 60),
        "expiring within 5 minutes"
    );
    assert!(needs_refresh(&fresh, NOW + 9 * 86_400), "older than 8 days");
}

#[test]
fn rotated_tokens_are_sealed_before_use() {
    let new_access = jwt(&json!({"exp": NOW + 3600}));
    let answer = json!({"access_token": new_access, "refresh_token": "rt-new"}).to_string();
    let stub = Stub::start(move |_| Reply::json(200, &answer));
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let auth = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap();
    assert_eq!(auth.refresh_token(), Some("rt-new"));
    let sealed = s.sealed(&s.resolve("1").unwrap()).unwrap();
    assert_eq!(sealed.refresh_token(), Some("rt-new"));
    assert_eq!(sealed.access_token(), Some(new_access.as_str()));
    let req = &stub.requests()[0];
    assert_eq!(req.path, "/oauth/token");
    let body: Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(body["client_id"], CLIENT_ID);
    assert_eq!(body["grant_type"], "refresh_token");
    assert_eq!(body["refresh_token"], "rt-1");
}

#[test]
fn a_revoked_refresh_token_signs_the_slot_out() {
    let stub = Stub::start(|_| {
        Reply::json(
            401,
            r#"{"error":{"code":"refresh_token_reused","message":"x"}}"#,
        )
    });
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let err = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap_err();
    assert!(matches!(err, RefreshError::Permanent(_)), "{err:?}");
    assert!(!err.to_string().contains("rt-"), "no token in the message");
    let a = s.resolve("1").unwrap();
    assert!(!a.signed_in);
    // A signed-out slot isn't refreshed again.
    let again = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap_err();
    assert!(matches!(again, RefreshError::Permanent(_)));
    assert_eq!(stub.requests().len(), 1);
}

#[test]
fn a_server_error_is_transient_and_keeps_the_slot() {
    let stub = Stub::start(|_| Reply::json(503, "{}"));
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let err = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap_err();
    assert!(matches!(err, RefreshError::Transient(_)));
    assert!(s.resolve("1").unwrap().signed_in);
}

#[test]
fn the_active_slot_is_never_refreshed() {
    let stub = Stub::start(|_| Reply::json(500, "{}"));
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    s.set_active(Some(a.num)).unwrap();
    assert!(fresh_sign_in(&s, &a, &endpoints(&stub), NOW).is_err());
    assert!(stub.requests().is_empty());
}

#[test]
fn classifies_like_codex() {
    let perm = |s, b: &str| matches!(classify(s, b.as_bytes()), RefreshError::Permanent(_));
    assert!(perm(400, r#"{"error":"invalid_grant"}"#));
    assert!(perm(400, r#"{"error":"refresh_token_expired"}"#));
    assert!(perm(401, "{}"));
    assert!(!perm(400, r#"{"error":"invalid_request"}"#));
    assert!(!perm(500, "not json"));
}

#[test]
fn only_the_leaseholder_refreshes_an_account() {
    use crate::provider::codex::lease::{self, Lease};
    let stub = Stub::start(|_| Reply::json(500, "{}"));
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let theirs = Lease {
        by: "other-machine".into(),
        mine: false,
        until: NOW + 60,
        confirmed: true,
    };
    lease::record(&s, &a.identity_key(), Some(theirs)).unwrap();
    let err = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap_err();
    assert!(matches!(err, RefreshError::Transient(m) if m.contains("another of your machines")));
    assert!(stub.requests().is_empty(), "no refresh request was sent");
    assert_eq!(s.resolve("1").unwrap().rev, a.rev);
}

#[test]
fn a_refresh_waits_for_the_slot_lock_and_uses_what_the_holder_sealed() {
    let stub = Stub::start(|_| Reply::json(500, "{}"));
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let mut newer = expiring("a@x.com", NOW + 3600);
    newer = newer
        .rotated(
            &Rotation {
                id_token: None,
                access_token: Some(jwt(&json!({"exp": NOW + 3600}))),
                refresh_token: Some("rt-other-process".into()),
            },
            NOW,
        )
        .unwrap();
    let held = s.slot_lock(a.num).unwrap();
    let got = std::thread::scope(|scope| {
        let waiter = scope.spawn(|| fresh_sign_in(&s, &a, &endpoints(&stub), NOW));
        std::thread::sleep(std::time::Duration::from_millis(150));
        // Another process finishes its refresh while holding the lock.
        s.store_rotation(a.num, &newer).unwrap();
        drop(held);
        waiter.join().unwrap()
    });
    assert_eq!(got.unwrap().refresh_token(), Some("rt-other-process"));
    assert!(stub.requests().is_empty(), "the spent token was not sent");
}

#[test]
fn a_reused_token_with_a_newer_sealed_copy_keeps_the_slot_signed_in() {
    use std::sync::Arc;
    let (_sb, s) = store();
    let s = Arc::new(s);
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let newer = expiring("a@x.com", NOW + 3600)
        .rotated(
            &Rotation {
                id_token: None,
                access_token: None,
                refresh_token: Some("rt-synced".into()),
            },
            NOW,
        )
        .unwrap();
    let (in_stub, num) = (Arc::clone(&s), a.num);
    let stub = Stub::start(move |_| {
        // A sync lands the other machine's rotation while the request is in flight.
        in_stub.store_rotation(num, &newer).unwrap();
        Reply::json(
            401,
            r#"{"error":{"code":"refresh_token_reused","message":"x"}}"#,
        )
    });
    let got = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap();
    assert_eq!(got.refresh_token(), Some("rt-synced"));
    assert!(s.resolve("1").unwrap().signed_in, "not marked signed out");
}

#[test]
fn a_switch_waits_for_a_refresh_of_its_target() {
    use crate::provider::codex::switch::switch;
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let rotated = expiring("a@x.com", NOW + 3600)
        .rotated(
            &Rotation {
                id_token: None,
                access_token: None,
                refresh_token: Some("rt-rotated".into()),
            },
            NOW,
        )
        .unwrap();
    let held = s.slot_lock(a.num).unwrap();
    std::thread::scope(|scope| {
        let switching = scope.spawn(|| switch(&s, "1", NOW));
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(!switching.is_finished(), "the switch waits for the lock");
        s.store_rotation(a.num, &rotated).unwrap();
        drop(held);
        switching.join().unwrap().unwrap();
    });
    let live = s.live().unwrap().read().unwrap().unwrap();
    assert_eq!(live.refresh_token(), Some("rt-rotated"));
}

#[test]
fn endpoint_overrides_apply_to_debug_builds_only() {
    // SAFETY: the only test that reads or writes HARYX_CODEX_AUTH_URL; nothing else in this
    // crate calls Endpoints::from_env.
    unsafe { std::env::set_var("HARYX_CODEX_AUTH_URL", "http://127.0.0.1:9/") };
    let got = Endpoints::from_env();
    // SAFETY: as above.
    unsafe { std::env::remove_var("HARYX_CODEX_AUTH_URL") };
    let want = if cfg!(debug_assertions) {
        "http://127.0.0.1:9"
    } else {
        AUTH_BASE
    };
    assert_eq!(got.auth, want);
    assert_eq!(got.chatgpt, CHATGPT_BASE);
}

#[test]
fn the_token_request_never_follows_a_redirect() {
    let stub = Stub::start(|r| {
        if r.path.starts_with("/elsewhere") {
            Reply::json(200, r#"{"access_token":"x"}"#)
        } else {
            Reply::json(307, "{}").header("Location", "/elsewhere")
        }
    });
    let (_sb, s) = store();
    let (a, _) = s
        .save(&expiring("a@x.com", NOW - 10), None, None, 1)
        .unwrap();
    let err = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap_err();
    assert!(matches!(err, RefreshError::Transient(_)), "{err:?}");
    assert_eq!(stub.requests().len(), 1, "the redirect was not followed");
}

/// `auth` with Codex's `tokens.oauth_provenance`.
fn with_provenance(auth: &AuthJson, issuer: &str, client_id: &str) -> AuthJson {
    let mut v: Value = serde_json::from_str(&auth.to_compact()).unwrap();
    v["tokens"]["oauth_provenance"] = json!({"issuer": issuer, "client_id": client_id});
    AuthJson::parse(&v.to_string()).unwrap()
}

#[test]
fn refreshes_where_codex_got_the_token_when_that_is_openai() {
    let plain = expiring("a@x.com", NOW - 10);
    let (url, client) = refresh_target(&plain, &Endpoints::openai());
    assert_eq!(url, "https://auth.openai.com/oauth/token");
    assert_eq!(client, CLIENT_ID);

    let staged = with_provenance(&plain, "https://auth-staging.openai.com/", "app_other123");
    let (url, client) = refresh_target(&staged, &Endpoints::openai());
    assert_eq!(url, "https://auth-staging.openai.com/oauth/token");
    assert_eq!(client, "app_other123");
}

#[test]
fn an_issuer_outside_openai_never_gets_the_refresh_token() {
    let plain = expiring("a@x.com", NOW - 10);
    for issuer in [
        "http://auth.openai.com",
        "https://evil.example",
        "https://openai.com.evil.example",
        "https://evilopenai.com",
        "https://auth.openai.com@evil.example",
        "https://auth.openai.com:8443",
        "https://auth.openai.com/x?y=1",
        "auth.openai.com",
        "",
    ] {
        let odd = with_provenance(&plain, issuer, "app_other123");
        let (url, client) = refresh_target(&odd, &Endpoints::openai());
        assert_eq!(url, "https://auth.openai.com/oauth/token", "{issuer}");
        assert_eq!(client, CLIENT_ID, "{issuer}");
    }
    let odd_client = with_provenance(&plain, "https://auth.openai.com", "app x\"");
    assert_eq!(
        refresh_target(&odd_client, &Endpoints::openai()).1,
        CLIENT_ID
    );
}

#[test]
fn a_refresh_sends_codexs_recorded_client_id() {
    let new_access = jwt(&json!({"exp": NOW + 3600}));
    let answer = json!({"access_token": new_access, "refresh_token": "rt-new"}).to_string();
    let stub = Stub::start(move |_| Reply::json(200, &answer));
    let (_sb, s) = store();
    let auth = with_provenance(
        &expiring("a@x.com", NOW - 10),
        "https://auth.openai.com",
        "app_other123",
    );
    let (a, _) = s.save(&auth, None, None, 1).unwrap();
    let auth = fresh_sign_in(&s, &a, &endpoints(&stub), NOW).unwrap();
    let body: Value = serde_json::from_str(&stub.requests()[0].body).unwrap();
    assert_eq!(body["client_id"], "app_other123");
    // Codex keeps the provenance with the rotated tokens; so does HaryX.
    let v: Value = serde_json::from_str(&auth.to_compact()).unwrap();
    assert_eq!(v["tokens"]["oauth_provenance"]["client_id"], "app_other123");
}
