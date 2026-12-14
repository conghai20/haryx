//! `wham/usage` parsing (known and unknown shapes), log readings, and the poll budget.

use super::*;
use crate::oauth::tests::stub::{Reply, Stub};
use crate::provider::codex::rollout::tests::sample;
use crate::provider::codex::store::tests::{auth, store};

const NOW: i64 = 1_796_000_000;

/// `wham/usage` as `RateLimitStatusPayload` serializes it.
fn wham(primary_pct: f64) -> Value {
    json!({
        "plan_type": "plus",
        "rate_limit": {
            "allowed": true,
            "limit_reached": false,
            "primary_window": {"used_percent": primary_pct, "limit_window_seconds": 18000,
                               "reset_after_seconds": 3600, "reset_at": NOW + 3600},
            "secondary_window": {"used_percent": 20, "limit_window_seconds": 604800,
                                 "reset_after_seconds": 86400, "reset_at": NOW + 86400}
        },
        "credits": {"has_credits": false, "unlimited": false, "balance": null},
        "additional_rate_limits": []
    })
}

#[test]
fn parses_the_usage_api() {
    let r = parse_api(&wham(42.5), NOW).unwrap();
    assert_eq!(r.plan.as_deref(), Some("plus"));
    assert_eq!(r.five_hour.as_ref().unwrap().used_pct, 42.5);
    assert_eq!(r.five_hour.as_ref().unwrap().resets_at, Some(NOW + 3600));
    assert_eq!(r.seven_day.as_ref().unwrap().window_s, Some(604_800));
    assert_eq!(r.source, Source::Api);
    assert_eq!(r.binding_pct(), Some(42.5));
}

#[test]
fn usage_api_is_lenient() {
    // Windows in the other order, reset only as "after", numbers as strings.
    let swapped = json!({"rate_limit": {
        "primary_window": {"used_percent": "7", "limit_window_seconds": 604800, "reset_after_seconds": 60},
        "secondary_window": {"used_percent": 3, "limit_window_seconds": 18000}
    }});
    let r = parse_api(&swapped, NOW).unwrap();
    assert_eq!(r.five_hour.unwrap().used_pct, 3.0);
    let week = r.seven_day.unwrap();
    assert_eq!((week.used_pct, week.resets_at), (7.0, Some(NOW + 60)));
    // Only one window, no plan.
    let one =
        json!({"rate_limit": {"primary_window": {"used_percent": 150}, "secondary_window": null}});
    let r = parse_api(&one, NOW).unwrap();
    assert_eq!(r.five_hour.unwrap().used_pct, 100.0, "clamped");
    assert!(r.seven_day.is_none() && r.plan.is_none());
    // Limit reached without detail still shows a full bar.
    let reached = json!({"rate_limit": {"limit_reached": true}});
    assert_eq!(parse_api(&reached, NOW).unwrap().binding_pct(), Some(100.0));
}

#[test]
fn unknown_usage_shapes_hide_the_bars() {
    for body in [
        json!({}),
        json!([1, 2]),
        json!({"rate_limit": "soon"}),
        json!({"rate_limit": {"primary_window": {"pct": 4}}}),
        json!({"limits": {"five_hour": 3}}),
    ] {
        assert_eq!(parse_api(&body, NOW), None, "{body}");
    }
}

#[test]
fn parses_rollout_rate_limits() {
    let rl = json!({"limit_id": "codex", "primary": {"used_percent": 61.0, "window_minutes": 300, "resets_at": NOW},
                    "secondary": {"used_percent": 9.0, "window_minutes": 10080, "resets_at": NOW + 9}, "plan_type": "pro"});
    let r = parse_log(&rl, NOW - 5).unwrap();
    assert_eq!(r.source, Source::Log);
    assert_eq!(r.five_hour.unwrap().window_s, Some(18_000));
    assert_eq!(r.seven_day.unwrap().used_pct, 9.0);
    assert_eq!(r.plan.as_deref(), Some("pro"));
    assert_eq!(parse_log(&json!({"credits": {}}), NOW), None);
}

#[test]
fn json_has_the_contract_fields() {
    let r = parse_api(&wham(50.0), NOW).unwrap();
    let v = usage_json(&r);
    let five = &v["fiveHour"];
    for key in [
        "utilization",
        "resetsAt",
        "source",
        "readAt",
        "expectedPct",
        "projectedExhaustionAt",
        "willLastToReset",
    ] {
        assert!(five.get(key).is_some(), "missing {key}");
    }
    assert_eq!(five["source"], "api");
    assert_eq!(five["utilization"], 50.0);
    // 4 of 5 hours have passed: 80% expected.
    assert_eq!(five["expectedPct"], 80.0);
    assert_eq!(five["willLastToReset"], true);
}

/// The log is dated `NOW`, so a test that reads "now" from it runs on the fixture's clock, not the
/// real one: the fixture sign-in (refreshed 2026-12-01) would look 8 days stale from 2026-12-09.
fn write_rollout(home: &std::path::Path, body: &str) {
    let day = home.join("sessions/2026/12/05");
    std::fs::create_dir_all(&day).unwrap();
    let file = day.join("rollout-2026-12-05T10-00-00-abc.jsonl");
    std::fs::write(&file, body).unwrap();
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(NOW as u64);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

#[test]
fn active_account_reads_the_newest_log_and_inactive_ones_the_api() {
    let stub = Stub::start(|req| {
        assert_eq!(req.path, "/wham/usage");
        assert!(req.header("authorization").unwrap().starts_with("Bearer "));
        assert_eq!(req.header("chatgpt-account-id"), Some("acct-b"));
        Reply::json(200, &wham(33.0).to_string())
    });
    let ep = Endpoints {
        auth: stub.base().into(),
        chatgpt: stub.base().into(),
    };
    let (_sb, s) = store();
    let (a, _) = s.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    let (b, _) = s.save(&auth("b@x.com", "1"), None, None, 1).unwrap();
    s.set_active(Some(a.num)).unwrap();
    s.log_switch(0, a.num).unwrap();
    write_rollout(s.codex_home(), &sample("acct-a", "user-a", 71.0));

    // The log is dated NOW (see write_rollout): ten seconds later it is the newest reading.
    let now = NOW + 10;
    let all = read_all(&s, &ep, now, true);
    assert_eq!(all[&a.num].source, Source::Log);
    assert_eq!(all[&a.num].five_hour.as_ref().unwrap().used_pct, 71.0);
    assert_eq!(all[&b.num].source, Source::Api);
    assert_eq!(all[&b.num].binding_pct(), Some(33.0));
    assert_eq!(
        stub.requests().len(),
        1,
        "only the inactive slot asks the API"
    );

    // Within the poll budget the cache answers, without a request.
    let again = read_all(&s, &ep, now + 30, true);
    assert_eq!(again[&b.num].binding_pct(), Some(33.0));
    assert_eq!(stub.requests().len(), 1);
    // Offline reads never call out either.
    read_all(&s, &ep, now + 10_000, false);
    assert_eq!(stub.requests().len(), 1);
}

#[test]
fn failures_back_off_and_never_fail_the_read() {
    let stub = Stub::start(|_| Reply::json(429, "{}"));
    let ep = Endpoints {
        auth: stub.base().into(),
        chatgpt: stub.base().into(),
    };
    let (_sb, s) = store();
    s.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    assert!(read_all(&s, &ep, NOW, true).is_empty());
    read_all(&s, &ep, NOW + 60, true);
    assert_eq!(stub.requests().len(), 1, "backed off after a 429");
}

#[test]
fn the_usage_request_never_follows_a_redirect() {
    let stub = Stub::start(|r| {
        if r.path.starts_with("/elsewhere") {
            Reply::json(200, &wham(1.0).to_string())
        } else {
            Reply::json(302, "{}").header("Location", "/elsewhere")
        }
    });
    let endpoints = Endpoints {
        auth: stub.base().to_owned(),
        chatgpt: stub.base().to_owned(),
    };
    let err = fetch(&endpoints, "tok", None, NOW).unwrap_err();
    assert_eq!(err.status(), Some(302));
    assert_eq!(stub.requests().len(), 1);
}

/// A rollout named `name`, modified at `mtime`.
fn write_rollout_at(home: &std::path::Path, name: &str, body: &str, mtime: i64) {
    let day = home.join("sessions/2026/12/05");
    std::fs::create_dir_all(&day).unwrap();
    let file = day.join(format!("rollout-2026-12-05T10-00-00-{name}.jsonl"));
    std::fs::write(&file, body).unwrap();
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(mtime as u64);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

#[test]
fn the_active_slot_reads_only_its_own_sessions_logs() {
    let (_sb, s) = store();
    let (a, _) = s.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    s.save(&auth("b@x.com", "1"), None, None, 1).unwrap();
    // A session started before the switch to A still runs as B, and wrote last.
    write_rollout_at(
        s.codex_home(),
        "mine",
        &sample("acct-a", "user-a", 40.0),
        NOW,
    );
    write_rollout_at(
        s.codex_home(),
        "old",
        &sample("acct-b", "user-b", 90.0),
        NOW + 5,
    );
    let r = newest_log_reading(&s, &a, 0).unwrap();
    assert_eq!(r.five_hour.unwrap().used_pct, 40.0);
}

#[test]
fn a_log_that_names_no_creator_still_counts() {
    let (_sb, s) = store();
    let (a, _) = s.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    // An older Codex wrote no creator ids.
    let body = sample("acct-a", "user-a", 55.0).replace(
        r#","creator_account_id":"acct-a","creator_user_id":"user-a""#,
        "",
    );
    assert!(!body.contains("creator_account_id"));
    write_rollout_at(s.codex_home(), "legacy", &body, NOW);
    let r = newest_log_reading(&s, &a, 0).unwrap();
    assert_eq!(r.five_hour.unwrap().used_pct, 55.0);
}

#[test]
fn model_specific_buckets_are_not_the_accounts_limits() {
    let window = json!({"used_percent": 97.0, "window_minutes": 300, "resets_at": NOW});
    let other = json!({"limit_id": "codex_bengalfox", "primary": window});
    assert_eq!(parse_log(&other, NOW), None);
    // No limit_id is Codex's main bucket, as Codex reads it.
    let unnamed = json!({"primary": window});
    assert!(parse_log(&unnamed, NOW).is_some());

    // The newest line is a model's bucket: the reading is the line before it.
    let (_sb, s) = store();
    let (a, _) = s.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    let main = sample("acct-a", "user-a", 30.0);
    let counted = main.lines().find(|l| l.contains("token_count")).unwrap();
    let last = counted.replace(r#""limit_id":"codex""#, r#""limit_id":"codex_bengalfox""#);
    let last = last.replace(r#""used_percent":30"#, r#""used_percent":99"#);
    write_rollout_at(s.codex_home(), "two", &format!("{main}\n{last}\n"), NOW);
    let r = newest_log_reading(&s, &a, 0).unwrap();
    assert_eq!(r.five_hour.unwrap().used_pct, 30.0);
}
