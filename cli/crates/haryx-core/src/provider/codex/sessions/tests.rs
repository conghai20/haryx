//! Recent sessions: order, limit, attribution, the limit flag and the contract shape.

use super::*;
use crate::provider::codex::history::summarise;
use crate::provider::codex::rollout::tests::sample;
use crate::provider::codex::store::tests::{auth, store};

const FIXTURE: &str =
    include_str!("../../../../../../../packages/contracts/haryx/sessions-codex.json");

fn session(id: &str, updated: i64) -> Session {
    Session {
        id: id.into(),
        started: updated - 60,
        updated,
        ..Session::default()
    }
}

#[test]
fn summarise_keeps_the_last_model_and_newest_limits() {
    let s = summarise(&sample("acct-a", "user-a", 100.0), 0);
    assert_eq!(s.model.as_deref(), Some("gpt-5.5-codex"));
    assert_eq!(s.updated, 1_796_464_805);
    let seen = s.limits.expect("a reading");
    assert_eq!(seen.at, 1_796_464_805);
    assert_eq!(seen.rate_limits["primary"]["used_percent"], 100.0);
}

#[test]
fn newest_first_and_limited() {
    let picked = pick(
        vec![
            session("old", 100),
            session("new", 300),
            session("mid", 200),
        ],
        &[],
        &[],
        2,
    );
    let ids: Vec<&str> = picked.iter().map(|r| r.session.id.as_str()).collect();
    assert_eq!(ids, ["new", "mid"]);
}

#[test]
fn sessions_without_an_id_are_left_out() {
    assert!(pick(vec![session("", 100)], &[], &[], 10).is_empty());
}

#[test]
fn limit_reached_when_either_window_is_full() {
    let full = summarise(&sample("acct-a", "user-a", 100.0), 0);
    let half = summarise(&sample("acct-a", "user-a", 50.0), 0);
    let none = session("x", 1);
    let picked = pick(vec![full, half, none], &[], &[], 10);
    let flags: Vec<bool> = picked.iter().map(Recent::limit_reached).collect();
    // `full` and `half` share an id and time; both are kept (dedup happens in the index).
    assert_eq!(flags.iter().filter(|f| **f).count(), 1);
    assert!(
        picked
            .iter()
            .any(|r| r.reading.is_none() && !r.limit_reached())
    );
}

#[test]
fn attributes_like_history_and_unknown_is_null() {
    let (_sb, st) = store();
    let (a, _) = st.save(&auth("a@x.com", "1"), None, None, 1).unwrap();
    let accounts = st.list().unwrap().0;
    let mine = summarise(&sample("acct-a", "user-a", 10.0), 0);
    let stranger = summarise(&sample("acct-z", "user-z", 10.0), 0);
    let picked = pick(vec![mine], &accounts, &[], 10);
    assert_eq!(picked[0].account.as_ref().map(|x| x.num), Some(a.num));
    let v = session_json(&picked[0]);
    assert_eq!(v["account"]["email"], "a@x.com");
    let picked = pick(vec![stranger], &accounts, &[], 10);
    assert!(session_json(&picked[0])["account"].is_null());
}

#[test]
fn project_is_the_last_folder() {
    assert_eq!(project_name("/work/app/").as_deref(), Some("app"));
    assert_eq!(project_name(r"C:\work\api").as_deref(), Some("api"));
    assert_eq!(project_name(""), None);
}

#[test]
fn reads_rollouts_from_codex_home() {
    let (_sb, st) = store();
    let day = st.codex_home().join("sessions/2026/12/05");
    std::fs::create_dir_all(&day).unwrap();
    std::fs::write(
        day.join("rollout-2026-12-05T10-00-00-0199.jsonl"),
        sample("acct-a", "user-a", 100.0),
    )
    .unwrap();
    let found = recent(&st, DEFAULT_LIMIT);
    assert_eq!(found.len(), 1);
    assert!(found[0].limit_reached());
}

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

#[test]
fn json_matches_the_contract() {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let (_sb, st) = store();
    st.save(&auth("a@x.com", "1"), Some("home"), None, 1)
        .unwrap();
    let accounts = st.list().unwrap().0;
    let s = summarise(&sample("acct-a", "user-a", 100.0), 0);
    let v = report_json(&pick(vec![s], &accounts, &[], 10));
    assert_eq!(keys(&v), keys(&fixture));
    let (got, want) = (&v["sessions"][0], &fixture["sessions"][0]);
    assert_eq!(keys(got), keys(want));
    assert_eq!(keys(&got["account"]), keys(&want["account"]));
    assert_eq!(keys(&got["limits"]), keys(&want["limits"]));
    assert_eq!(
        keys(&got["limits"]["fiveHour"]),
        keys(&want["limits"]["fiveHour"])
    );
    assert_eq!(got["limitReached"], true);
    // The fixture's second session: unknown account, no reading.
    assert!(fixture["sessions"][1]["account"].is_null());
    assert!(fixture["sessions"][1]["limits"].is_null());
}
