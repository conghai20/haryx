use std::path::Path;

use serde_json::{Map, Value, json};

use super::install::{apply_install, apply_uninstall, bridge_command, is_bridge};
use super::{SOURCE, advance, default_line, reading};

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
