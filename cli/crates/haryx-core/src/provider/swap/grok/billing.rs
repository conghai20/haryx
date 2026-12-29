//! Grok credits: `GET <proxy>/billing?format=credits` (grok-build
//! `xai-grok-shell/src/extensions/billing.rs`), with Grok's own headers.
//!
//! The answer is `{"config": {...}}` (grok-build `BillingConfigResponse`). Read in this order:
//! 1. `creditUsagePercent` with `currentPeriod {type, start, end}` (what Grok itself shows);
//! 2. unified-billing accounts (`isUnifiedBillingUser`): `sharedPool` / `weeklyCredits` /
//!    `subscriptionCredits` / `includedCredits`, read tolerantly (their inner shape is not in
//!    grok-build's source);
//! 3. the older `monthlyLimit` / `used` (cents, `{"val": n}`) with `billingPeriodStart/End`.
//!
//! An answer none of these fit is an error for that slot (`usageError`), never a failed `list`.

use std::time::Duration;

use serde_json::{Map, Value};

use super::text;
use crate::error::{Error, Result};
use crate::oauth::http::{self, FetchError};
use crate::provider::swap::tool::{Usage, UsageWindow};

pub const PROXY_BASE: &str = "https://cli-chat-proxy.grok.com/v1";
const TIMEOUT: Duration = Duration::from_secs(20);
const POOLS: [&str; 4] = [
    "sharedPool",
    "weeklyCredits",
    "subscriptionCredits",
    "includedCredits",
];

/// One credits reading for the sign-in `entry` (an OAuth entry: `key`, `user_id`).
pub fn read(
    base: &str,
    entry: &Map<String, Value>,
    version: Option<&str>,
    now: i64,
) -> Result<Usage> {
    let key = text(entry, "key").unwrap_or_default();
    let user = text(entry, "user_id").unwrap_or_default();
    let bearer = format!("Bearer {key}");
    let mut headers = vec![
        ("authorization", bearer.as_str()),
        ("x-xai-token-auth", "xai-grok-cli"),
        ("x-userid", user),
        ("accept", "application/json"),
    ];
    if let Some(v) = version {
        headers.push(("x-grok-client-version", v));
    }
    let url = format!("{}/billing?format=credits", base.trim_end_matches('/'));
    let answer = match http::get_no_redirect(&url, &headers, TIMEOUT) {
        Ok(resp) => resp
            .json()
            .map_err(|_| Error::General("Grok's billing answer is not JSON".into()))?,
        Err(FetchError::Http { status, .. }) if status == 401 || status == 403 => {
            return Err(Error::General(format!(
                "Grok refused the sign-in (HTTP {status})"
            )));
        }
        Err(e) => return Err(Error::General(format!("Grok billing: {e}"))),
    };
    parse(&answer, now)
}

/// A credits answer as a [`Usage`].
pub fn parse(answer: &Value, now: i64) -> Result<Usage> {
    let root = answer.as_object().ok_or_else(|| unknown("not an object"))?;
    let config = root
        .get("config")
        .and_then(Value::as_object)
        .unwrap_or(root);
    let plan = [root, config]
        .iter()
        .find_map(|m| text(m, "subscriptionTier"))
        .map(str::to_owned);
    let unified = config.get("isUnifiedBillingUser").and_then(Value::as_bool) == Some(true);
    let windows = credits_percent(config)
        .map(|w| vec![w])
        .or_else(|| {
            unified
                .then(|| pools(root, config))
                .filter(|w| !w.is_empty())
        })
        .or_else(|| legacy(config).map(|w| vec![w]))
        .ok_or_else(|| unknown("no usage fields"))?;
    Ok(Usage {
        plan,
        windows,
        read_at: now,
    })
}

fn unknown(why: &str) -> Error {
    Error::General(format!(
        "Grok's billing answer has an unknown shape ({why})"
    ))
}

fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}

/// Cents as `{"val": n}` (proto3 omits a zero, so `{}` is 0), or a bare number.
fn cents(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Object(m) => Some(m.get("val").and_then(Value::as_f64).unwrap_or(0.0)),
        other => other.as_f64(),
    }
}

fn time(v: Option<&Value>) -> Option<i64> {
    v.and_then(Value::as_str)?
        .parse::<jiff::Timestamp>()
        .ok()
        .map(|t| t.as_second())
}

fn window(kind: &'static str, pct: f64, start: Option<i64>, end: Option<i64>) -> UsageWindow {
    UsageWindow {
        kind,
        utilization: pct.clamp(0.0, 100.0),
        resets_at: end,
        period_s: start.zip(end).map(|(s, e)| e - s).filter(|p| *p > 0),
    }
}

fn kind_of(period_type: Option<&str>) -> &'static str {
    match period_type {
        Some(t) if t.to_ascii_uppercase().contains("WEEK") => "week",
        _ => "month",
    }
}

fn credits_percent(config: &Map<String, Value>) -> Option<UsageWindow> {
    let pct = number(config.get("creditUsagePercent"))?;
    let period = config.get("currentPeriod").and_then(Value::as_object);
    let field = |f: &str| period.and_then(|p| p.get(f));
    let start = time(field("start")).or_else(|| time(config.get("billingPeriodStart")));
    let end = time(field("end")).or_else(|| time(config.get("billingPeriodEnd")));
    let kind = kind_of(field("type").and_then(Value::as_str));
    Some(window(kind, pct, start, end))
}

fn pools(root: &Map<String, Value>, config: &Map<String, Value>) -> Vec<UsageWindow> {
    POOLS
        .iter()
        .filter_map(|name| {
            let pool = config
                .get(*name)
                .or_else(|| root.get(*name))
                .and_then(Value::as_object)?;
            pool_window(name, pool)
        })
        .collect()
}

fn pool_window(name: &str, pool: &Map<String, Value>) -> Option<UsageWindow> {
    let first = |fields: &[&str]| fields.iter().find_map(|f| pool.get(*f));
    let pct = number(first(&[
        "usagePercent",
        "creditUsagePercent",
        "percentUsed",
        "usedPercent",
    ]))
    .or_else(|| {
        let used = cents(first(&["used", "usedCredits"]))?;
        let limit = cents(first(&["limit", "total", "monthlyLimit", "credits"]))?;
        (limit > 0.0).then_some(used / limit * 100.0)
    })?;
    let period = pool.get("currentPeriod").and_then(Value::as_object);
    let start = time(first(&["start", "periodStart", "billingPeriodStart"]))
        .or_else(|| time(period.and_then(|p| p.get("start"))));
    let end = time(first(&["end", "periodEnd", "resetsAt", "billingPeriodEnd"]))
        .or_else(|| time(period.and_then(|p| p.get("end"))));
    let period_type = first(&["type", "periodType"])
        .or_else(|| period.and_then(|p| p.get("type")))
        .and_then(Value::as_str);
    let kind = if name == "weeklyCredits" {
        "week"
    } else {
        kind_of(period_type)
    };
    Some(window(kind, pct, start, end))
}

fn legacy(config: &Map<String, Value>) -> Option<UsageWindow> {
    let limit = cents(config.get("monthlyLimit"))?;
    let used = cents(config.get("used"))?;
    if limit <= 0.0 {
        return None;
    }
    let start = time(config.get("billingPeriodStart"));
    let end = time(config.get("billingPeriodEnd"));
    Some(window("month", used / limit * 100.0, start, end))
}
