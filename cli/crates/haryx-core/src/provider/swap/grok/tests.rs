//! The Grok adapter against a temporary `auth.json` and a local HTTP stub (no network).

use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::locking::FileLock;
use crate::oauth::tests::stub::{Reply, Stub};
use crate::provider::lease::{self, Lease};
use crate::provider::swap::SwapStore;
use crate::provider::swap::fake::store;
use crate::provider::swap::refresh::{RefreshError, fresh_sign_in};

const NOW: i64 = 1_800_000_000;

fn grok(dir: &TempDir, base: &str) -> GrokTool {
    let endpoints = Endpoints {
        proxy: format!("{base}/v1"),
        token: format!("{base}/oauth2/token"),
    };
    GrokTool::at(&dir.path().join("auth.json"), endpoints).with_version(Some("1.32.0"))
}

fn oauth(user: &str, access: &str, rt: &str, expires_at: i64) -> Value {
    json!({
        "key": access,
        "auth_mode": "oidc",
        "create_time": "2026-12-01T00:00:00Z",
        "user_id": user,
        "email": format!("{user}@example.com"),
        "refresh_token": rt,
        "expires_at": jiff::Timestamp::from_second(expires_at).unwrap().to_string(),
        "oidc_client_id": CLIENT_ID,
        "team_id": "t-1",
    })
}

fn secret(v: &Value) -> Secret {
    Secret::new(v.to_string())
}

fn file(dir: &TempDir) -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir.path().join("auth.json")).unwrap()).unwrap()
}

fn write_file(dir: &TempDir, v: &Value) {
    std::fs::write(dir.path().join("auth.json"), v.to_string()).unwrap();
}

#[test]
fn an_oauth_switch_replaces_only_the_oauth_entry() {
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, "http://127.0.0.1:9");
    let other = json!({"key": "legacy", "auth_mode": "web_login", "user_id": "x"});
    write_file(
        &dir,
        &json!({
            OAUTH_SCOPE: oauth("alice", "a1", "r1", NOW),
            API_KEY_SCOPE: {"key": "xai-key-1234", "auth_mode": "api_key"},
            "https://accounts.x.ai/sign-in": other,
        }),
    );
    let bob = oauth("bob", "b1", "rb", NOW);
    tool.write_live(&secret(&bob)).unwrap();
    let now = file(&dir);
    assert_eq!(now[OAUTH_SCOPE], bob);
    assert_eq!(now[API_KEY_SCOPE]["key"], "xai-key-1234");
    assert_eq!(now["https://accounts.x.ai/sign-in"], other);
    assert_eq!(tool.read_live().unwrap(), Some(secret(&bob)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.path().join("auth.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn an_api_key_switch_drops_the_oauth_entry_and_keeps_the_rest() {
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, "http://127.0.0.1:9");
    write_file(
        &dir,
        &json!({OAUTH_SCOPE: oauth("alice", "a1", "r1", NOW), "other": {"k": 1}}),
    );
    let key = tool.api_key("xai-secret-wxyz").unwrap().unwrap();
    tool.write_live(&key).unwrap();
    let now = file(&dir);
    assert!(now.get(OAUTH_SCOPE).is_none());
    assert_eq!(now[API_KEY_SCOPE]["key"], "xai-secret-wxyz");
    assert_eq!(now["other"], json!({"k": 1}));
    assert_eq!(tool.read_live().unwrap(), Some(key));
}

#[test]
fn clearing_removes_the_live_entry_only_and_a_damaged_file_is_left_alone() {
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, "http://127.0.0.1:9");
    write_file(
        &dir,
        &json!({OAUTH_SCOPE: oauth("alice", "a1", "r1", NOW), "other": 1}),
    );
    tool.clear_live().unwrap();
    assert_eq!(file(&dir), json!({"other": 1}));
    assert_eq!(tool.read_live().unwrap(), None);

    std::fs::write(dir.path().join("auth.json"), "{not json").unwrap();
    assert!(tool.read_live().is_err());
    assert!(
        tool.write_live(&secret(&oauth("bob", "b", "r", NOW)))
            .is_err()
    );
    let text = std::fs::read_to_string(dir.path().join("auth.json")).unwrap();
    assert_eq!(text, "{not json");
}

#[test]
fn every_access_waits_for_groks_lock() {
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, "http://127.0.0.1:9").with_lock_timeout(Duration::from_millis(200));
    let held = FileLock::lock(dir.path().join(LOCK_FILE), Duration::from_secs(1)).unwrap();
    let err = tool
        .write_live(&secret(&oauth("bob", "b", "r", NOW)))
        .unwrap_err();
    assert!(matches!(err, Error::Lock(_)), "{err}");
    assert!(!dir.path().join("auth.json").exists());
    drop(held);
    tool.write_live(&secret(&oauth("bob", "b", "r", NOW)))
        .unwrap();
}

#[test]
fn identity_is_the_user_id_or_a_key_hash_and_never_a_token() {
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, "http://127.0.0.1:9");
    let id = tool
        .identity(&secret(&oauth("u-42", "tok", "rt", NOW)))
        .unwrap();
    assert_eq!(id.key, "u-42");
    assert_eq!(id.email.as_deref(), Some("u-42@example.com"));
    assert_eq!(id.credential, Credential::Oauth);

    let key = tool.api_key(" xai-secret-wxyz\n").unwrap().unwrap();
    let id = tool.identity(&key).unwrap();
    assert_eq!(id.credential, Credential::ApiKey);
    assert_eq!(id.key_hint.as_deref(), Some("wxyz"));
    assert!(id.key.starts_with("api_key:") && !id.key.contains("secret"));
    assert!(tool.api_key("two words").is_err());
    assert!(tool.identity(&Secret::new("nope")).is_err());
    assert_eq!(
        tool.sign_in(),
        SignIn::Command(vec!["grok".into(), "login".into()])
    );
    assert_eq!(tool.cli_processes(), &["grok"]);
}

#[test]
fn usage_sends_groks_headers_and_reads_the_credits_answer() {
    let stub = Stub::start(|_| {
        Reply::json(
            200,
            r#"{"config":{"creditUsagePercent":42.5,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"2026-06-01T00:00:00Z","end":"2026-06-08T00:00:00Z"},"isUnifiedBillingUser":true},"subscriptionTier":"SuperGrok"}"#,
        )
    });
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, stub.base());
    let usage = tool
        .usage(&secret(&oauth("u-1", "tok-a", "rt", NOW)))
        .unwrap()
        .unwrap();
    assert_eq!(usage.plan.as_deref(), Some("SuperGrok"));
    let w = &usage.windows[0];
    assert_eq!((w.kind, w.utilization), ("week", 42.5));
    assert_eq!(w.period_s, Some(7 * 86_400));
    let req = &stub.requests()[0];
    assert_eq!(req.path, "/v1/billing?format=credits");
    assert_eq!(req.header("authorization"), Some("Bearer tok-a"));
    assert_eq!(req.header("x-xai-token-auth"), Some("xai-grok-cli"));
    assert_eq!(req.header("x-userid"), Some("u-1"));
    assert_eq!(req.header("x-grok-client-version"), Some("1.32.0"));
    // An API key has no credits reading, and makes no request.
    let key = tool.api_key("xai-k-1234").unwrap().unwrap();
    assert_eq!(tool.usage(&key).unwrap(), None);
    assert_eq!(stub.requests().len(), 1);
}

#[test]
fn usage_without_a_known_version_omits_the_header_and_a_401_is_an_error() {
    let stub = Stub::start(|_| Reply::json(401, "{}"));
    let dir = TempDir::new().unwrap();
    let endpoints = Endpoints {
        proxy: stub.base().into(),
        token: String::new(),
    };
    let tool = GrokTool::at(&dir.path().join("auth.json"), endpoints).with_version(None);
    let err = tool.usage(&secret(&oauth("u", "t", "r", NOW))).unwrap_err();
    assert!(err.to_string().contains("401"));
    assert!(!err.to_string().contains("Bearer"));
    assert!(stub.requests()[0].header("x-grok-client-version").is_none());
}

#[test]
fn billing_shapes_legacy_pools_and_unknown() {
    let legacy = json!({"config": {"monthlyLimit": {"val": 2000}, "used": {"val": 500},
        "billingPeriodStart": "2025-04-01T00:00:00Z", "billingPeriodEnd": "2025-05-01T00:00:00Z"}});
    let u = billing::parse(&legacy, NOW).unwrap();
    assert_eq!(
        (u.windows[0].kind, u.windows[0].utilization),
        ("month", 25.0)
    );
    assert_eq!(u.windows[0].period_s, Some(30 * 86_400));

    let pools = json!({"config": {"isUnifiedBillingUser": true,
        "weeklyCredits": {"used": {"val": 30}, "limit": {"val": 120}},
        "subscriptionCredits": {"usagePercent": 10.0, "periodEnd": "2027-01-01T00:00:00Z"}}});
    let u = billing::parse(&pools, NOW).unwrap();
    assert_eq!(
        (u.windows[0].kind, u.windows[0].utilization),
        ("week", 25.0)
    );
    assert_eq!(u.windows[1].kind, "month");
    assert!(u.windows[1].resets_at.is_some());

    assert!(billing::parse(&json!({"config": {"isUnifiedBillingUser": true}}), NOW).is_err());
    assert!(billing::parse(&json!([1]), NOW).is_err());
}

#[test]
fn refresh_posts_the_form_and_keeps_every_other_field() {
    let stub = Stub::start(|_| {
        Reply::json(
            200,
            r#"{"access_token":"new-a","refresh_token":"new-r","expires_in":3600}"#,
        )
    });
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, stub.base());
    let old = oauth("u-1", "old-a", "old/r+", NOW + 60);
    assert!(tool.needs_refresh(&secret(&old), NOW));
    assert!(!tool.needs_refresh(&secret(&oauth("u-1", "a", "r", NOW + 3600)), NOW));
    let fresh: Value =
        serde_json::from_str(tool.refresh(&secret(&old), NOW).unwrap().expose()).unwrap();
    assert_eq!(fresh["key"], "new-a");
    assert_eq!(fresh["refresh_token"], "new-r");
    assert_eq!(fresh["team_id"], "t-1");
    assert_eq!(
        fresh["expires_at"]
            .as_str()
            .unwrap()
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second(),
        NOW + 3600
    );
    let req = &stub.requests()[0];
    assert_eq!(req.path, "/oauth2/token");
    assert_eq!(
        req.body,
        format!("grant_type=refresh_token&client_id={CLIENT_ID}&refresh_token=old%2Fr%2B")
    );
}

#[test]
fn refresh_errors_are_spent_or_transient() {
    assert!(matches!(
        token::classify(400, br#"{"error":"invalid_grant"}"#),
        RefreshError::Spent(_)
    ));
    assert!(matches!(token::classify(401, b""), RefreshError::Spent(_)));
    assert!(matches!(
        token::classify(503, b""),
        RefreshError::Transient(_)
    ));
}

/// A store with one parked (non-active) Grok slot near expiry.
fn parked(tool: &GrokTool, s: &SwapStore, rt: &str) -> crate::provider::swap::Account {
    let sign_in = secret(&oauth("u-1", "old-a", rt, NOW + 30));
    let identity = tool.identity(&sign_in).unwrap();
    s.save(&sign_in, &identity, None, None, 1).unwrap().0
}

#[test]
fn a_parked_sign_in_is_refreshed_and_sealed_before_use() {
    let stub = Stub::start(|_| {
        Reply::json(
            200,
            r#"{"access_token":"new-a","refresh_token":"new-r","expires_in":3600}"#,
        )
    });
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, stub.base());
    let (_sb, s) = store();
    let account = parked(&tool, &s, "old-r");
    let fresh = fresh_sign_in(&s, &tool, &account, NOW).unwrap();
    assert!(fresh.expose().contains("new-r"));
    assert_eq!(s.sealed(&account).unwrap(), fresh);
    // Fresh now: no second request.
    fresh_sign_in(&s, &tool, &account, NOW).unwrap();
    assert_eq!(stub.requests().len(), 1);
}

#[test]
fn a_spent_refresh_token_signs_the_slot_out_unless_a_newer_copy_exists() {
    let stub = Stub::start(|_| Reply::json(400, r#"{"error":"invalid_grant"}"#));
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, stub.base());
    let (_sb, s) = store();
    let account = parked(&tool, &s, "old-r");
    // The live file holds a newer copy of the same account (Grok signed in as it).
    let newer = oauth("u-1", "live-a", "live-r", NOW + 30);
    write_file(&dir, &json!({OAUTH_SCOPE: newer}));
    assert_eq!(
        fresh_sign_in(&s, &tool, &account, NOW).unwrap(),
        secret(&newer)
    );
    assert!(s.find("1").unwrap().signed_in);

    std::fs::remove_file(dir.path().join("auth.json")).unwrap();
    let err = fresh_sign_in(&s, &tool, &account, NOW).unwrap_err();
    assert!(matches!(err, RefreshError::Spent(_)));
    assert!(!s.find("1").unwrap().signed_in);
}

#[test]
fn the_active_slot_and_another_machines_lease_are_never_refreshed() {
    let stub = Stub::start(|_| Reply::json(500, "{}"));
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, stub.base());
    let (_sb, s) = store();
    let account = parked(&tool, &s, "old-r");
    s.set_active(Some(account.num)).unwrap();
    fresh_sign_in(&s, &tool, &account, NOW).unwrap();
    s.set_active(None).unwrap();
    let theirs = Lease {
        by: "other".into(),
        mine: false,
        until: NOW + 3600,
        confirmed: true,
    };
    lease::record(&s, &account.identity, Some(theirs)).unwrap();
    let err = fresh_sign_in(&s, &tool, &account, NOW).unwrap_err();
    assert!(matches!(err, RefreshError::Transient(_)));
    assert!(stub.requests().is_empty());
}

#[test]
fn only_oauth_sign_ins_rotate_and_their_expiry_orders_two_copies() {
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, "http://127.0.0.1:9");
    let signed_in = secret(&oauth("u-1", "a", "r", NOW + 3600));
    assert!(tool.rotates(&signed_in));
    assert_eq!(tool.expires_at(&signed_in), Some(NOW + 3600));
    let key = tool.api_key("xai-abcdefgh1234").unwrap().unwrap();
    assert!(!tool.rotates(&key));
    assert_eq!(tool.expires_at(&key), None);
    assert!(!tool.rotates(&Secret::new("not json")));
}

#[test]
fn a_proxy_override_must_be_https_or_loopback_http() {
    for ok in [
        "https://proxy.example.com/v1",
        "https://proxy.example.com:8443/v1/",
        "http://127.0.0.1:8080/v1",
        "http://localhost/v1",
        "http://[::1]:9000/v1",
        "HTTPS://Proxy.Example.com/v1",
    ] {
        assert!(proxy::check(ok).is_ok(), "{ok} should be accepted");
    }
    for bad in [
        "http://proxy.example.com/v1",
        "http://127.0.0.1.evil.com/v1",
        "http://localhost.evil.com/v1",
        "https://user:pw@proxy.example.com/v1",
        "https://proxy.example.com@evil.com/v1",
        "ftp://proxy.example.com/v1",
        "proxy.example.com/v1",
        "https:///v1",
        "https://",
        "https://exa mple.com/v1",
        "https://example.com\\@evil.com/v1",
    ] {
        assert!(proxy::check(bad).is_err(), "{bad} should be refused");
    }
}

#[test]
fn an_unsafe_proxy_override_falls_back_to_grok_with_a_warning() {
    let (url, warning) = proxy::pick(&[
        (
            "GROK_CLI_CHAT_PROXY_BASE_URL",
            Some("http://evil.example.com/v1"),
        ),
        ("GROK_PROXY_URL", Some("https://fine.example.com/v1")),
    ]);
    assert_eq!(url, billing::PROXY_BASE);
    let warning = warning.expect("a warning");
    assert!(
        warning.contains("GROK_CLI_CHAT_PROXY_BASE_URL"),
        "{warning}"
    );
    assert!(!warning.contains("evil"), "{warning}");

    let (url, warning) = proxy::pick(&[
        ("GROK_CLI_CHAT_PROXY_BASE_URL", Some("  ")),
        ("GROK_PROXY_URL", Some("https://fine.example.com/v1/")),
    ]);
    assert_eq!(url, "https://fine.example.com/v1");
    assert!(warning.is_none());

    let (url, warning) = proxy::pick(&[("GROK_PROXY_URL", None)]);
    assert_eq!(url, billing::PROXY_BASE);
    assert!(warning.is_none());
}

#[test]
fn the_proxy_warning_shows_in_the_tools_warnings() {
    let dir = TempDir::new().unwrap();
    let tool = grok(&dir, "http://127.0.0.1:1").with_warnings(Some("look out".into()));
    assert_eq!(tool.warnings(), vec!["look out".to_owned()]);
    assert!(grok(&dir, "http://127.0.0.1:1").warnings().is_empty());
}
