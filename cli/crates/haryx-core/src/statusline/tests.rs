use std::path::Path;

use serde_json::{Map, Value, json};

use super::install::{apply_install, apply_uninstall, bridge_command, is_bridge};
use super::{
    HOLD_S, NEAR_LINE_HOLD_S, Owner, SOURCE, SWITCH_SETTLE_S, advance, answered_since,
    default_line, hold_for, owner, reading,
};
use crate::usage_store::LiveHold;

/// Epoch seconds of 2026-12-01T20:40:00Z and 2026-12-02T11:00:00Z.
const FIVE_RESET: i64 = 1_796_157_600;
const WEEK_RESET: i64 = 1_796_209_200;

fn input(five: f64, week: f64) -> Value {
    json!({
        "session_id": "s",
        "rate_limits": {
            "five_hour": {"used_percentage": five, "resets_at": FIVE_RESET},
            "seven_day": {"used_percentage": week, "resets_at": WEEK_RESET},
        }
    })
}

fn fresh(five: f64, week: f64) -> Map<String, Value> {
    reading(&input(five, week)).expect("a reading")
}

/// Before both resets: 2026-12-01T19:40:00Z.
const NOW: f64 = (FIVE_RESET - 3600) as f64;

/// A stored reading whose seven-day window resets at `week_reset` instead of [`WEEK_RESET`].
fn stored_with_week_reset(week_reset: &str) -> Value {
    let mut r = fresh(40.0, 98.0);
    r["seven_day"]["resets_at"] = json!(week_reset);
    Value::Object(r)
}

// --- owner -----------------------------------------------------------------------------------

#[test]
fn a_reading_in_the_stored_windows_is_the_accounts() {
    let stored = Value::Object(fresh(40.0, 70.0));
    assert_eq!(owner(Some(&stored), &fresh(42.0, 71.0), NOW), Owner::Same);
}

#[test]
fn another_seven_day_reset_before_the_stored_one_passes_is_another_account() {
    // The stored week ends in 8 hours; the reading's ends 6 days later: an idle session still
    // showing the account it ran on before the switch.
    let stored = stored_with_week_reset("2026-12-01T12:00:00+00:00");
    let at = 1_796_100_000.0; // 2026-12-01T04:40Z, before the stored reset
    assert_eq!(owner(Some(&stored), &fresh(2.0, 5.0), at), Owner::Other);
}

#[test]
fn a_matching_five_hour_window_does_not_vouch_for_another_week() {
    let mut stored = fresh(40.0, 98.0);
    stored["seven_day"]["resets_at"] = json!("2026-12-01T22:00:00+00:00");
    assert_eq!(
        owner(Some(&Value::Object(stored)), &fresh(41.0, 16.0), NOW),
        Owner::Other
    );
}

#[test]
fn a_reading_without_the_five_hour_window_is_judged_by_the_week() {
    let mut stale = fresh(2.0, 5.0);
    stale.remove("five_hour");
    let mut stored = fresh(40.0, 98.0);
    stored["seven_day"]["resets_at"] = json!("2026-12-01T22:00:00+00:00");
    assert_eq!(
        owner(Some(&Value::Object(stored)), &stale, NOW),
        Owner::Other
    );
}

#[test]
fn windows_past_their_reset_cannot_tell() {
    let stored = stored_with_week_reset("2026-11-25T11:00:00+00:00");
    let mut stored = stored.as_object().unwrap().clone();
    stored["five_hour"]["resets_at"] = json!("2026-12-01T15:40:00+00:00");
    assert_eq!(
        owner(Some(&Value::Object(stored)), &fresh(3.0, 1.0), NOW),
        Owner::Unknown
    );
    assert_eq!(owner(None, &fresh(3.0, 1.0), NOW), Owner::Unknown);
}

#[test]
fn reset_rounding_between_sources_is_the_same_owner() {
    let mut stored = fresh(40.0, 70.0);
    stored["seven_day"]["resets_at"] = json!("2026-12-02T10:59:59.941904+00:00");
    assert_eq!(
        owner(Some(&Value::Object(stored)), &fresh(41.0, 70.0), NOW),
        Owner::Same
    );
}

// --- answered_since --------------------------------------------------------------------------

fn transcript_with(lines: &[Value]) -> tempfile::NamedTempFile {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new().unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
    file
}

/// 2026-12-03T12:00:00Z.
const SWITCH: f64 = 1_796_299_200.0;

#[test]
fn a_response_well_after_the_switch_counts() {
    let t = transcript_with(&[
        json!({"type": "assistant", "timestamp": "2026-12-03T12:10:00.000Z"}),
        json!({"type": "user", "timestamp": "2026-12-03T12:11:00.000Z"}),
    ]);
    assert!(answered_since(Some(SWITCH), Some(t.path())));
}

#[test]
fn a_response_before_or_just_after_the_switch_does_not() {
    let before =
        transcript_with(&[json!({"type": "assistant", "timestamp": "2026-12-03T01:44:34.418Z"})]);
    assert!(!answered_since(Some(SWITCH), Some(before.path())));
    let in_flight = SWITCH + SWITCH_SETTLE_S - 1.0;
    let at = jiff::Timestamp::from_second(in_flight as i64)
        .unwrap()
        .to_string();
    let racing = transcript_with(&[json!({"type": "assistant", "timestamp": at})]);
    assert!(!answered_since(Some(SWITCH), Some(racing.path())));
}

#[test]
fn no_transcript_or_no_response_does_not_count() {
    assert!(!answered_since(Some(SWITCH), None));
    assert!(!answered_since(
        Some(SWITCH),
        Some(std::path::Path::new("/nonexistent/t.jsonl"))
    ));
    let silent = transcript_with(&[json!({"type": "user", "timestamp": "2026-12-03T12:30:00Z"})]);
    assert!(!answered_since(Some(SWITCH), Some(silent.path())));
}

#[test]
fn no_recorded_switch_trusts_the_session() {
    assert!(answered_since(None, None));
}

#[test]
fn reads_both_windows_as_store_readings() {
    let r = fresh(98.0, 79.0);
    assert_eq!(r["five_hour"]["pct"], json!(98.0));
    assert_eq!(
        r["five_hour"]["resets_at"],
        json!("2026-12-01T20:40:00+00:00")
    );
    assert_eq!(r["seven_day"]["pct"], json!(79.0));
    assert!(r["seven_day"]["countdown"].is_string());
    assert_eq!(r["source"], json!(SOURCE));
}

#[test]
fn no_rate_limits_is_no_reading() {
    assert!(reading(&json!({"session_id": "s"})).is_none());
    assert!(reading(&json!({"rate_limits": {}})).is_none());
    let bad = json!({"rate_limits": {"five_hour": {"used_percentage": "x"}}});
    assert!(reading(&bad).is_none());
}

#[test]
fn a_rise_in_the_same_window_is_stored() {
    let stored = Value::Object(fresh(90.0, 79.0));
    let next = advance(Some(&stored), &fresh(92.0, 79.0)).expect("stored");
    assert_eq!(next["five_hour"]["pct"], json!(92.0));
}

#[test]
fn a_lower_figure_in_the_same_window_is_an_older_reading() {
    let stored = Value::Object(fresh(92.0, 80.0));
    assert!(advance(Some(&stored), &fresh(90.0, 80.0)).is_none());
    assert!(advance(Some(&stored), &fresh(93.0, 79.0)).is_none());
}

#[test]
fn the_same_reading_says_nothing_new() {
    let stored = Value::Object(fresh(92.0, 80.0));
    assert!(advance(Some(&stored), &fresh(92.0, 80.0)).is_none());
}

#[test]
fn a_new_window_is_stored_even_at_a_lower_figure() {
    let mut old = fresh(98.0, 80.0);
    old["five_hour"]["resets_at"] = json!("2026-12-01T15:40:00+00:00");
    let next = advance(Some(&Value::Object(old)), &fresh(3.0, 80.0)).expect("stored");
    assert_eq!(next["five_hour"]["pct"], json!(3.0));
}

#[test]
fn reset_rounding_between_sources_is_the_same_window() {
    let mut old = fresh(92.0, 80.0);
    old["five_hour"]["resets_at"] = json!("2026-12-01T20:39:59.837967+00:00");
    assert!(advance(Some(&Value::Object(old)), &fresh(91.0, 80.0)).is_none());
}

#[test]
fn scoped_windows_are_kept_and_a_refusal_mark_dropped() {
    let mut old = fresh(90.0, 79.0);
    old.insert("scoped".into(), json!([{"name": "Fable", "pct": 40.0}]));
    old.insert("rejected".into(), json!({"retry_after_s": 30}));
    old.insert("source".into(), json!("headers"));
    let next = advance(Some(&Value::Object(old)), &fresh(91.0, 79.0)).expect("stored");
    assert_eq!(next["scoped"][0]["name"], json!("Fable"));
    assert!(next.get("rejected").is_none());
    assert_eq!(next["source"], json!(SOURCE));
}

#[test]
fn nothing_stored_yet_takes_the_reading() {
    assert!(advance(None, &fresh(10.0, 5.0)).is_some());
}

#[test]
fn default_line_names_the_account_and_both_windows() {
    assert_eq!(
        default_line(&input(98.0, 79.4), Some("work")),
        "work · 5h 98% · 7d 79%"
    );
    assert_eq!(default_line(&input(98.0, 79.4), None), "5h 98% · 7d 79%");
    assert_eq!(default_line(&json!({}), Some("work")), "work");
    assert_eq!(default_line(&json!({}), None), "");
}

#[test]
fn install_keeps_the_previous_statusline_and_is_idempotent() {
    let mut settings = Map::new();
    settings.insert(
        "statusLine".into(),
        json!({"type": "command", "command": "~/bin/line.sh"}),
    );
    settings.insert("model".into(), json!("opus"));
    let previous = apply_install(&mut settings, "/usr/local/bin/haryx ai statusline run");
    assert_eq!(previous.unwrap()["command"], json!("~/bin/line.sh"));
    assert_eq!(
        settings["statusLine"]["command"],
        json!("/usr/local/bin/haryx ai statusline run")
    );
    assert_eq!(settings["model"], json!("opus"));
    assert!(apply_install(&mut settings, "/x/haryx ai statusline run").is_none());
}

#[test]
fn uninstall_puts_back_the_previous_statusline_or_removes_it() {
    let mut settings = Map::new();
    apply_install(&mut settings, "haryx ai statusline run");
    let previous = json!({"type": "command", "command": "line.sh"});
    assert!(apply_uninstall(&mut settings, Some(&previous)));
    assert_eq!(settings["statusLine"], previous);

    let mut settings = Map::new();
    apply_install(&mut settings, "haryx ai statusline run");
    assert!(apply_uninstall(&mut settings, Some(&Value::Null)));
    assert!(!settings.contains_key("statusLine"));
}

#[test]
fn uninstall_leaves_a_statusline_that_is_not_the_bridge() {
    let mut settings = Map::new();
    settings.insert(
        "statusLine".into(),
        json!({"type": "command", "command": "mine.sh"}),
    );
    assert!(!apply_uninstall(&mut settings, None));
    assert_eq!(settings["statusLine"]["command"], json!("mine.sh"));
}

#[test]
fn bridge_command_uses_stable_paths() {
    assert!(is_bridge("/usr/local/bin/haryx ai statusline run"));
    assert!(!is_bridge("haryx ai statusline"));
    if !cfg!(windows) {
        assert_eq!(
            bridge_command(Path::new("/opt/homebrew/Cellar/haryx/0.3.4/bin/haryx")),
            "/opt/homebrew/bin/haryx ai statusline run"
        );
        assert_eq!(
            bridge_command(Path::new("/Applications/Hary X.app/Contents/MacOS/haryx")),
            "\"/Applications/Hary X.app/Contents/MacOS/haryx\" ai statusline run"
        );
    }
}

// --- hold_for --------------------------------------------------------------------------------

fn hold(five: f64, week: f64, weekly: Option<f64>) -> LiveHold {
    hold_for(&Value::Object(fresh(five, week)), 95.0, weekly, &[])
}

#[test]
fn far_from_every_line_a_reading_holds_the_account_then_its_plan_applies() {
    assert_eq!(hold(79.0, 50.0, None), LiveHold::ThenPlan(HOLD_S));
}

#[test]
fn near_a_line_a_reading_holds_briefly_then_the_account_is_due() {
    // A session refused at the limit sends no further reading, so the endpoint has to take over
    // within the urgent cadence, not after a full hold.
    assert_eq!(hold(80.0, 50.0, None), LiveHold::ThenDue(NEAR_LINE_HOLD_S));
    assert_eq!(hold(10.0, 99.0, None), LiveHold::ThenDue(NEAR_LINE_HOLD_S));
    assert_eq!(hold(100.0, 50.0, None), LiveHold::ThenDue(NEAR_LINE_HOLD_S));
}

#[test]
fn the_weekly_window_is_measured_against_its_own_line() {
    assert_eq!(hold(10.0, 84.0, Some(100.0)), LiveHold::ThenPlan(HOLD_S));
    assert_eq!(
        hold(10.0, 85.0, Some(100.0)),
        LiveHold::ThenDue(NEAR_LINE_HOLD_S)
    );
}
