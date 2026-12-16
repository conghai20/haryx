//! The requests the Kiro adapter makes, with the sign-in it is switching (facts from Kiro 1.7.43's
//! bundled extensions, read for facts only):
//!
//! - who the account is, its plan and its credits: `GET https://q.<region>.amazonaws.com/
//!   getUsageLimits?origin=AI_EDITOR&resourceType=AGENTIC_REQUEST&profileArn=…&isEmailRequired=true`
//!   with `Authorization: Bearer <access token>`. Kiro's tokens are opaque, so this is the only way
//!   to learn whose a sign-in is;
//! - a social sign-in's refresh: `POST https://prod.us-east-1.auth.desktop.kiro.dev/refreshToken`
//!   with `{"refreshToken"}`;
//! - an IAM Identity Center / Builder ID refresh: `POST https://oidc.<region>.amazonaws.com/token`
//!   with `{clientId, clientSecret, refreshToken, grantType: "refresh_token"}`.
//!
//! Refresh tokens rotate: the caller seals the answer before using it. Tokens go only to these
//! hosts, never through a redirect, and never into an error or a log.

use std::time::Duration;

use serde_json::{Value, json};

use super::super::refresh::RefreshError;
use super::super::tool::{Usage, UsageWindow};
use crate::error::{Error, Result};
use crate::oauth::USER_AGENT;
use crate::oauth::http::{self, FetchError};

pub const SOCIAL_REFRESH_URL: &str = "https://prod.us-east-1.auth.desktop.kiro.dev/refreshToken";
/// The regions Kiro's own client sends requests to (its `q.<region>` endpoint list).
const USAGE_REGIONS: &[&str] = &["us-east-1", "eu-central-1"];
const TIMEOUT: Duration = Duration::from_secs(20);
/// A month, for the pace forecast.
const MONTH_S: i64 = 30 * 24 * 3600;

/// Who a sign-in belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub user_id: String,
    pub email: Option<String>,
    pub plan: Option<String>,
}

/// Kiro's services, as the adapter calls them. [`SystemKiro`] on a real machine, a fake in tests.
pub trait KiroApi: Send + Sync {
    /// `getUsageLimits` for `access`; the parsed body.
    fn usage_limits(&self, region: &str, access: &str, profile_arn: &str) -> Result<Value>;
    /// A JSON `POST` to a refresh endpoint; the parsed body, or the failure classified.
    fn refresh(&self, url: &str, body: &Value) -> std::result::Result<Value, RefreshError>;
}

pub struct SystemKiro;

impl KiroApi for SystemKiro {
    fn usage_limits(&self, region: &str, access: &str, profile_arn: &str) -> Result<Value> {
        if !USAGE_REGIONS.contains(&region) {
            return Err(Error::Credential(format!(
                "HaryX does not read Kiro usage in {region}"
            )));
        }
        let url = format!(
            "https://q.{region}.amazonaws.com/getUsageLimits?origin=AI_EDITOR\
             &resourceType=AGENTIC_REQUEST&isEmailRequired=true&profileArn={}",
            encode(profile_arn)
        );
        let auth = format!("Bearer {access}");
        let headers = [
            ("Authorization", auth.as_str()),
            ("Accept", "application/json"),
            ("User-Agent", USER_AGENT),
        ];
        let resp = http::get_no_redirect(&url, &headers, TIMEOUT).map_err(usage_error)?;
        resp.json().map_err(usage_error)
    }

    fn refresh(&self, url: &str, body: &Value) -> std::result::Result<Value, RefreshError> {
        let headers = [
            ("Content-Type", "application/json"),
            ("Accept", "application/json"),
            ("User-Agent", USER_AGENT),
        ];
        let bytes = body.to_string().into_bytes();
        match http::post_no_redirect(url, &headers, &bytes, TIMEOUT) {
            Ok(resp) => resp
                .json()
                .map_err(|_| RefreshError::Transient("Kiro's refresh answer is not JSON".into())),
            Err(FetchError::Http { status, body, .. }) => Err(classify(status, &body)),
            Err(e) => Err(RefreshError::Transient(format!("Kiro refresh failed: {e}"))),
        }
    }
}

/// Percent-encoding for a query value.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A failed usage request in words, never with its headers or body.
fn usage_error(e: FetchError) -> Error {
    Error::Credential(match e {
        FetchError::Http { status: 401, .. } | FetchError::Http { status: 403, .. } => {
            "Kiro refused the sign-in; open Kiro on this account, or sign in again".into()
        }
        FetchError::Http { status, .. } => format!("Kiro answered HTTP {status}"),
        FetchError::Timeout => "Kiro did not answer in time".into(),
        FetchError::Json(_) => "Kiro's answer was not JSON".into(),
        other => format!("could not reach Kiro: {other}"),
    })
}

/// A refused refresh is spent (sign in again); anything else is worth trying later.
pub fn classify(status: u16, body: &[u8]) -> RefreshError {
    let code = serde_json::from_slice::<Value>(body).ok().and_then(|v| {
        ["error", "code", "__type"]
            .iter()
            .find_map(|k| v.get(*k).and_then(Value::as_str).map(str::to_owned))
    });
    let refused = matches!(status, 400 | 401 | 403)
        && code.as_deref().is_none_or(|c| {
            let c = c.to_ascii_lowercase();
            c.contains("invalid") || c.contains("expired") || c.contains("unauthorized")
        });
    if refused {
        RefreshError::Spent(format!(
            "Kiro refused the refresh ({}); sign in again",
            code.unwrap_or_else(|| format!("HTTP {status}"))
        ))
    } else {
        RefreshError::Transient(format!("Kiro refresh failed: HTTP {status}"))
    }
}

/// The region of a Kiro profile ARN (`arn:aws:codewhisperer:<region>:<account>:profile/<id>`).
pub fn region_of(profile_arn: &str) -> Option<&str> {
    let mut parts = profile_arn.split(':');
    (parts.next()? == "arn").then_some(())?;
    parts.nth(2).filter(|r| is_region(r))
}

/// An AWS region name: `us-east-1`, `us-gov-west-1`, …
pub fn is_region(r: &str) -> bool {
    let parts: Vec<&str> = r.split('-').collect();
    (3..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        && parts
            .last()
            .is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit()))
}

/// The body of an IAM Identity Center refresh.
pub fn idc_body(client_id: &str, client_secret: &str, refresh_token: &str) -> Value {
    json!({
        "clientId": client_id,
        "clientSecret": client_secret,
        "refreshToken": refresh_token,
        "grantType": "refresh_token",
    })
}

fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
}

/// A timestamp Kiro sends as epoch seconds, epoch milliseconds or RFC 3339.
fn instant(v: Option<&Value>) -> Option<i64> {
    let v = v?;
    if let Some(s) = v.as_str() {
        return super::signin::seconds(s);
    }
    let n = v.as_f64()?;
    Some(if n > 1e12 {
        (n / 1000.0) as i64
    } else {
        n as i64
    })
}

/// Who the account is, from `getUsageLimits`'s `userInfo`.
pub fn who(body: &Value) -> Result<Who> {
    let info = body.get("userInfo");
    let field = |k: &str| {
        info.and_then(|i| i.get(k))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let user_id = field("userId")
        .ok_or_else(|| Error::Credential("Kiro did not say which account this is".into()))?;
    Ok(Who {
        user_id,
        email: field("email"),
        plan: plan(body),
    })
}

fn plan(body: &Value) -> Option<String> {
    body.get("subscriptionInfo")
        .and_then(|s| s.get("subscriptionTitle"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// One breakdown's credits used and its limit, an active free trial's added in.
fn credits(entry: &Value) -> Option<(f64, f64)> {
    let pick = |e: &Value, precise: &str, plain: &str| {
        number(e.get(precise)).or_else(|| number(e.get(plain)))
    };
    let mut used = pick(entry, "currentUsageWithPrecision", "currentUsage")?;
    let mut limit = pick(entry, "usageLimitWithPrecision", "usageLimit")?;
    if let Some(trial) = entry.get("freeTrialInfo")
        && trial.get("freeTrialStatus").and_then(Value::as_str) == Some("ACTIVE")
    {
        used += pick(trial, "currentUsageWithPrecision", "currentUsage").unwrap_or(0.0);
        limit += pick(trial, "usageLimitWithPrecision", "usageLimit").unwrap_or(0.0);
    }
    (limit > 0.0).then_some((used, limit))
}

/// `getUsageLimits` as a [`Usage`]: one `month` window for the plan's credits, resetting at
/// `nextDateReset`.
pub fn parse_usage(body: &Value, now: i64) -> Usage {
    let window = body
        .get("usageBreakdownList")
        .and_then(Value::as_array)
        .and_then(|list| list.iter().find_map(credits))
        .map(|(used, limit)| UsageWindow {
            kind: "month",
            utilization: (used / limit * 100.0).clamp(0.0, 100.0),
            resets_at: instant(body.get("nextDateReset")),
            period_s: Some(MONTH_S),
        });
    Usage {
        plan: plan(body),
        windows: window.into_iter().collect(),
        read_at: now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> Value {
        json!({
            "subscriptionInfo": {"subscriptionTitle": "KIRO PRO"},
            "nextDateReset": 1_767_225_600,
            "userInfo": {"userId": "u-123", "email": "a@example.com"},
            "usageBreakdownList": [{
                "resourceType": "CREDIT",
                "currentUsageWithPrecision": 450.5,
                "usageLimitWithPrecision": 1000.0,
                "freeTrialInfo": {"freeTrialStatus": "EXPIRED", "usageLimit": 500},
            }],
        })
    }

    #[test]
    fn usage_is_one_month_window_of_credits() {
        let u = parse_usage(&body(), 10);
        assert_eq!(u.plan.as_deref(), Some("KIRO PRO"));
        assert_eq!(u.windows.len(), 1);
        let w = &u.windows[0];
        assert_eq!(w.kind, "month");
        assert!((w.utilization - 45.05).abs() < 1e-9);
        assert_eq!(w.resets_at, Some(1_767_225_600));
        assert_eq!(u.read_at, 10);
    }

    #[test]
    fn an_active_trial_adds_its_credits_and_milliseconds_are_read() {
        let mut b = body();
        b["usageBreakdownList"][0]["freeTrialInfo"] =
            json!({"freeTrialStatus": "ACTIVE", "currentUsage": 50, "usageLimit": 1000});
        b["nextDateReset"] = json!(1_767_225_600_000_i64);
        let w = parse_usage(&b, 0).windows.remove(0);
        assert!((w.utilization - 25.025).abs() < 1e-9);
        assert_eq!(w.resets_at, Some(1_767_225_600));
    }

    #[test]
    fn no_limit_gives_no_window() {
        let b = json!({"usageBreakdownList": [{"currentUsage": 3, "usageLimit": 0}]});
        assert!(parse_usage(&b, 0).windows.is_empty());
    }

    #[test]
    fn who_needs_a_user_id() {
        let w = who(&body()).unwrap();
        assert_eq!(w.user_id, "u-123");
        assert_eq!(w.email.as_deref(), Some("a@example.com"));
        assert_eq!(w.plan.as_deref(), Some("KIRO PRO"));
        assert!(who(&json!({"userInfo": {"email": "a@b"}})).is_err());
    }

    #[test]
    fn the_region_comes_from_the_profile_arn_and_is_checked() {
        let arn = "arn:aws:codewhisperer:eu-central-1:111122223333:profile/P";
        assert_eq!(region_of(arn), Some("eu-central-1"));
        assert_eq!(region_of("arn:aws:codewhisperer:evil.com/x:1:p"), None);
        assert_eq!(region_of("nonsense"), None);
        assert!(is_region("us-gov-west-1"));
        assert!(!is_region("us-east"));
        assert!(!is_region("q.example.com"));
    }

    #[test]
    fn usage_is_never_read_outside_kiros_regions() {
        let err = SystemKiro
            .usage_limits("ap-south-1", "aoa-token", "arn")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("ap-south-1") && !err.contains("aoa-token"),
            "{err}"
        );
    }

    #[test]
    fn a_refused_refresh_is_spent_and_a_server_error_is_not() {
        let spent = classify(400, br#"{"error":"invalid_grant"}"#);
        assert!(matches!(spent, RefreshError::Spent(_)));
        assert!(matches!(classify(401, b""), RefreshError::Spent(_)));
        assert!(matches!(classify(503, b""), RefreshError::Transient(_)));
        assert!(matches!(
            classify(400, br#"{"error":"ThrottlingException"}"#),
            RefreshError::Transient(_)
        ));
    }

    #[test]
    fn query_values_are_encoded() {
        assert_eq!(encode("arn:aws/x y"), "arn%3Aaws%2Fx%20y");
    }
}
