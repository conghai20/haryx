//! A [`Usage`] reading in the contract's shape (`accounts-<id>.json`):
//! `{"windows": [{kind, utilization, resetsAt, source, readAt, expectedPct,
//! projectedExhaustionAt, willLastToReset}]}`.

use serde_json::{Map, Value, json};

use super::tool::{Usage, UsageWindow};
use crate::json_output::timestamp;
use crate::pace;

const DAY_S: i64 = 86_400;
const WEEK_S: i64 = 7 * DAY_S;
const MONTH_S: i64 = 30 * DAY_S;

/// The window's length when the adapter gave none.
fn default_period(kind: &str) -> i64 {
    match kind {
        "day" => DAY_S,
        "week" => WEEK_S,
        _ => MONTH_S,
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// One window, with the pace forecast `pace.rs` gives the other providers.
pub fn window_json(w: &UsageWindow, read_at: i64) -> Value {
    let resets_iso = w.resets_at.map(|t| timestamp(t as f64));
    let mut out = Map::new();
    out.insert("kind".into(), json!(w.kind));
    out.insert("utilization".into(), json!(round1(w.utilization)));
    out.insert("resetsAt".into(), resets_iso.clone().unwrap_or(Value::Null));
    out.insert("source".into(), json!("api"));
    out.insert("readAt".into(), timestamp(read_at as f64));
    let params = pace::PaceParams {
        period_s: w.period_s.unwrap_or_else(|| default_period(w.kind)) as f64,
        ..pace::PaceParams::default()
    };
    let entry = json!({"pct": w.utilization, "resets_at": resets_iso});
    let result = pace::compute_pace_with(Some(&entry), Some(read_at as f64), params);
    out.insert(
        "expectedPct".into(),
        result.map_or(Value::Null, |r| json!(round1(r.expected_pct))),
    );
    out.insert(
        "projectedExhaustionAt".into(),
        result
            .and_then(|r| pace::projected_exhaustion_ts(&r, read_at as f64))
            .map_or(Value::Null, timestamp),
    );
    out.insert(
        "willLastToReset".into(),
        result
            .and_then(|r| pace::will_last_to_reset(&r))
            .map_or(Value::Null, Value::Bool),
    );
    Value::Object(out)
}

/// `{"windows": [...]}` for `list --json`.
pub fn usage_json(usage: &Usage) -> Value {
    let windows: Vec<Value> = usage
        .windows
        .iter()
        .map(|w| window_json(w, usage.read_at))
        .collect();
    json!({ "windows": windows })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_window_carries_its_forecast() {
        let usage = Usage {
            plan: Some("SuperGrok".into()),
            windows: vec![UsageWindow {
                kind: "month",
                utilization: 42.04,
                resets_at: Some(1_798_761_600),
                period_s: Some(31 * DAY_S),
            }],
            read_at: 1_797_400_000,
        };
        let v = usage_json(&usage);
        let w = &v["windows"][0];
        assert_eq!(w["kind"], "month");
        assert_eq!(w["utilization"], 42.0);
        assert_eq!(w["source"], "api");
        assert!(w["expectedPct"].is_number());
        assert!(w["willLastToReset"].is_boolean());
    }
}
