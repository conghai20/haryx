//! Rollout summaries, the incremental index, attribution and the report shape.

use super::*;
use crate::provider::codex::rollout::tests::sample;
use crate::provider::codex::store::tests::{auth, store};
use crate::usage_history::report::By;
use serde_json::Value;

fn token_count(ts: &str, total: (u64, u64), last: (u64, u64)) -> String {
    format!(
        r#"{{"timestamp":"{ts}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{},"cached_input_tokens":0,"output_tokens":{},"reasoning_output_tokens":0,"total_tokens":0}},"last_token_usage":{{"input_tokens":{},"cached_input_tokens":0,"output_tokens":{},"reasoning_output_tokens":0,"total_tokens":0}}}},"rate_limits":null}}}}"#,
        total.0, total.1, last.0, last.1
    )
}

#[test]
fn summarises_a_rollout_with_the_real_field_names() {
    let s = summarise(&sample("acct-a", "user-a", 10.0), 0);
    assert_eq!(s.id, "0199-sess");
    assert_eq!(s.cwd, "/work/app");
    assert_eq!(s.account_id.as_deref(), Some("acct-a"));
    assert_eq!(s.buckets.len(), 1);
    let b = &s.buckets[0];
    assert_eq!(b.model, "gpt-5.5-codex");
    assert_eq!(
        (b.replies, b.input, b.cached_input, b.output, b.reasoning),
        (1, 1200, 200, 300, 100)
    );
    assert_eq!(b.hour % 3600, 0);
}

#[test]
fn a_repeated_total_is_not_counted_twice() {
    let text = [
        r#"{"timestamp":"2026-12-05T10:00:00Z","type":"turn_context","payload":{"model":"gpt-5"}}"#.to_owned(),
        token_count("2026-12-05T10:00:01Z", (10, 5), (10, 5)),
        token_count("2026-12-05T10:00:02Z", (10, 5), (10, 5)),
        token_count("2026-12-05T10:00:03Z", (30, 6), (20, 1)),
        r#"{"timestamp":"2026-12-05T10:00:04Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{}}}"#.to_owned(),
        "not json".to_owned(),
    ]
    .join("\n");
    let s = summarise(&text, 0);
    let b = &s.buckets[0];
    assert_eq!((b.replies, b.input, b.output), (2, 30, 6));
}

#[test]
fn attribution_by_creator_then_switch_log() {
    let (_sb, st) = store();
    let (a, _) = st.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    let (b, _) = st.save(&auth("b@x.com", "1"), None, None, 1).unwrap();
    let accounts = st.list().unwrap().0;
    let switches = vec![(100, a.num), (200, b.num)];
    let by_creator = Session {
        account_id: Some("acct-a".into()),
        user_id: Some("user-a".into()),
        started: 250,
        ..Session::default()
    };
    assert_eq!(
        owner(&by_creator, &accounts, &switches),
        (Some(a.num), false)
    );
    let stranger = Session {
        account_id: Some("acct-z".into()),
        started: 250,
        ..Session::default()
    };
    assert_eq!(owner(&stranger, &accounts, &switches), (None, false));
    let api_key = Session {
        started: 250,
        ..Session::default()
    };
    assert_eq!(owner(&api_key, &accounts, &switches), (Some(b.num), true));
    let before_haryx = Session {
        started: 50,
        ..Session::default()
    };
    assert_eq!(owner(&before_haryx, &accounts, &switches), (None, false));
}

#[test]
fn the_index_reads_only_changed_files() {
    let (_sb, st) = store();
    st.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    let day = st.codex_home().join("sessions/2026/12/05");
    std::fs::create_dir_all(&day).unwrap();
    let file = day.join("rollout-2026-12-05T10-00-00-0199.jsonl");
    std::fs::write(&file, sample("acct-a", "user-a", 10.0)).unwrap();
    assert_eq!(sessions(&st).len(), 1);
    let index = std::fs::read_to_string(st.root().join(INDEX_FILE)).unwrap();
    assert!(index.contains("0199-sess"));
    assert!(!index.contains("eyJ"), "no tokens in the index");
    // Rewrite the index entry by hand: an unchanged file is not read again.
    let tampered = index.replace("/work/app", "/from/index");
    std::fs::write(st.root().join(INDEX_FILE), tampered).unwrap();
    assert_eq!(sessions(&st)[0].cwd, "/from/index");
    // A grown file is.
    let mut text = sample("acct-a", "user-a", 10.0);
    text.push_str("{}\n");
    std::fs::write(&file, text).unwrap();
    assert_eq!(sessions(&st)[0].cwd, "/work/app");
    std::fs::remove_file(&file).unwrap();
    assert!(sessions(&st).is_empty());
}

#[test]
fn report_json_adds_codex_token_kinds() {
    let (_sb, st) = store();
    st.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    let day = st.codex_home().join("archived_sessions");
    std::fs::create_dir_all(&day).unwrap();
    std::fs::write(
        day.join("rollout-2026-12-05T10-00-00-0199.jsonl"),
        sample("acct-a", "user-a", 10.0),
    )
    .unwrap();
    let rows = rows(&st, 0);
    let q = Query {
        since: 0,
        by: By::Account,
        account: None,
        project: None,
    };
    let v = report_json(&rows, &q);
    assert_eq!(v["provider"], "codex");
    assert_eq!(v["estimate"], true);
    let row = &v["rows"][0];
    assert_eq!(row["key"], "1");
    assert_eq!(row["input"], 1000);
    assert_eq!(row["cachedInput"], 200);
    assert_eq!(row["output"], 300);
    assert_eq!(row["reasoning"], 100);
    assert_eq!(v["total"]["reasoning"], 100);
    assert!(row["cost"].is_number() || row["cost"].is_null());
}

#[test]
fn report_matches_the_contract() {
    const FIXTURE: &str =
        include_str!("../../../../../../../packages/contracts/haryx/usage-report-codex.json");
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let keys = |v: &Value| {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    };
    let (_sb, st) = store();
    st.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    let day = st.codex_home().join("sessions/2026/12/05");
    std::fs::create_dir_all(&day).unwrap();
    std::fs::write(
        day.join("rollout-2026-12-05T10-00-00-0199.jsonl"),
        sample("acct-a", "user-a", 10.0),
    )
    .unwrap();
    let q = Query {
        since: 0,
        by: By::Account,
        account: None,
        project: None,
    };
    let v = report_json(&rows(&st, 0), &q);
    assert_eq!(keys(&v), keys(&fixture));
    assert_eq!(keys(&v["rows"][0]), keys(&fixture["rows"][0]));
    assert_eq!(keys(&v["total"]), keys(&fixture["total"]));
}
