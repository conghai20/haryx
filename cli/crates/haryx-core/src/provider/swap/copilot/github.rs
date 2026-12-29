//! The two GitHub calls the Copilot adapter makes, with the token it is switching (never
//! refreshed: `gho_` tokens have no refresh token):
//!
//! - `GET /user` for the GitHub login, when the keychain account name does not carry it;
//! - `GET /copilot_internal/user` for the plan and the premium-request quota.

use std::time::Duration;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::oauth::USER_AGENT;
use crate::oauth::http::{self, FetchError};
use crate::provider::swap::tool::{Usage, UsageWindow};

const API: &str = "https://api.github.com";
const API_VERSION: &str = "2025-04-01";
const TIMEOUT: Duration = Duration::from_secs(15);
/// A month, for the pace forecast when GitHub gives only the reset date.
const MONTH_S: i64 = 30 * 24 * 3600;

/// GitHub's REST API, as the adapter calls it. [`SystemGitHub`] on a real machine, a fake in tests.
pub trait GitHubApi: Send + Sync {
    /// `GET {API}{path}` with `Authorization: token <token>`; the parsed JSON body.
    fn get(&self, path: &str, token: &str) -> Result<Value>;
}

pub struct SystemGitHub;

impl GitHubApi for SystemGitHub {
    fn get(&self, path: &str, token: &str) -> Result<Value> {
        let auth = format!("token {token}");
        let headers = [
            ("Authorization", auth.as_str()),
            ("Accept", "application/json"),
            ("X-GitHub-Api-Version", API_VERSION),
            ("User-Agent", USER_AGENT),
        ];
        let url = format!("{API}{path}");
        // No redirect: the token must never follow GitHub to another host.
        let resp = http::get_no_redirect(&url, &headers, TIMEOUT).map_err(fetch_error)?;
        resp.json().map_err(fetch_error)
    }
}

/// A failure in words, never with the request's headers or body.
fn fetch_error(e: FetchError) -> Error {
    let why = match e {
        FetchError::Http { status, .. } => return http_error(status),
        FetchError::Timeout => "GitHub did not answer in time".into(),
        FetchError::Json(_) => "GitHub's answer was not JSON".into(),
        other => format!("could not reach GitHub: {other}"),
    };
    Error::Credential(why)
}

/// The start of the error for a refused or rate-limited call (HTTP 403, 429).
const LIMITED: &str = "GitHub refused or limited the request";

/// GitHub's answer `status`, in words.
pub(crate) fn http_error(status: u16) -> Error {
    Error::Credential(match status {
        401 => {
            "GitHub refused the Copilot sign-in (401): sign in again with `copilot login`".into()
        }
        403 | 429 => format!(
            "{LIMITED} (HTTP {status}); HaryX asks again on its next run, the reading shown is stale"
        ),
        _ => format!("GitHub answered HTTP {status}"),
    })
}

/// Whether `err` is GitHub refusing or rate-limiting a call: no more calls with that token
/// this run.
pub(crate) fn is_limited(err: &Error) -> bool {
    matches!(err, Error::Credential(why) if why.starts_with(LIMITED))
}

/// Whether `host` is github.com, the only host whose tokens HaryX sends to [`API`].
pub fn is_github_com(host: &str) -> bool {
    host.eq_ignore_ascii_case("github.com") || host.eq_ignore_ascii_case("www.github.com")
}

/// The login of the account `token` belongs to.
pub fn login(api: &dyn GitHubApi, token: &str) -> Result<String> {
    let user = api.get("/user", token)?;
    user.get("login")
        .and_then(Value::as_str)
        .filter(|l| is_login(l))
        .map(str::to_owned)
        .ok_or_else(|| Error::Credential("GitHub did not say which account this is".into()))
}

/// A GitHub login: 1 to 39 letters, digits or hyphens.
pub fn is_login(s: &str) -> bool {
    (1..=39).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Copilot's plan and quota for `token`.
pub fn usage(api: &dyn GitHubApi, token: &str, now: i64) -> Result<Usage> {
    let body = api.get("/copilot_internal/user", token)?;
    parse_usage(&body, now)
}

/// `copilot_internal/user` as a [`Usage`]: one `month` window for premium requests (paid plans,
/// `quota_snapshots.premium_interactions`) or the free tier's most used limit
/// (`limited_user_quotas`, counting down from `monthly_quotas`). Unlimited quotas give no window.
pub fn parse_usage(body: &Value, now: i64) -> Result<Usage> {
    let plan = body
        .get("copilot_plan")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let premium = body
        .get("quota_snapshots")
        .and_then(|q| q.get("premium_interactions"));
    let window = match premium {
        Some(snapshot) => paid_window(snapshot, reset_at(body, "quota_reset_date"))?,
        None => free_window(body)?,
    };
    if plan.is_none() && window.is_none() && premium.is_none() && !has_free_quota(body) {
        return Err(unknown_shape());
    }
    Ok(Usage {
        plan,
        windows: window.into_iter().collect(),
        read_at: now,
    })
}

fn unknown_shape() -> Error {
    Error::Validation("GitHub's Copilot usage answer has a shape HaryX does not know".into())
}

fn reset_at(body: &Value, key: &str) -> Option<i64> {
    let text = body.get(key).and_then(Value::as_str)?;
    // A bare date (`2027-01-01`) is midnight UTC.
    let iso = match text.len() {
        10 => format!("{text}T00:00:00Z"),
        _ => text.to_owned(),
    };
    crate::oauth::parse_iso_epoch(&iso).map(|t| t as i64)
}

fn month_window(utilization: f64, resets_at: Option<i64>) -> UsageWindow {
    UsageWindow {
        kind: "month",
        utilization: utilization.clamp(0.0, 100.0),
        resets_at,
        period_s: Some(MONTH_S),
    }
}

fn paid_window(snapshot: &Value, resets_at: Option<i64>) -> Result<Option<UsageWindow>> {
    if snapshot.get("unlimited").and_then(Value::as_bool) == Some(true) {
        return Ok(None);
    }
    let percent_remaining = snapshot.get("percent_remaining").and_then(Value::as_f64);
    let counted = || {
        let entitlement = snapshot.get("entitlement").and_then(Value::as_f64)?;
        let remaining = snapshot.get("remaining").and_then(Value::as_f64)?;
        (entitlement > 0.0).then_some(remaining / entitlement * 100.0)
    };
    match percent_remaining.or_else(counted) {
        Some(left) => Ok(Some(month_window(100.0 - left, resets_at))),
        None => Err(unknown_shape()),
    }
}

fn has_free_quota(body: &Value) -> bool {
    body.get("limited_user_quotas")
        .is_some_and(Value::is_object)
}

/// The free tier: `limited_user_quotas` is what is left of each `monthly_quotas` limit (chat,
/// completions); the window is the one closest to running out.
fn free_window(body: &Value) -> Result<Option<UsageWindow>> {
    let Some(left) = body.get("limited_user_quotas").and_then(Value::as_object) else {
        return Ok(None);
    };
    let totals = body.get("monthly_quotas").and_then(Value::as_object);
    let used = left.iter().filter_map(|(name, remaining)| {
        let total = totals?.get(name)?.as_f64().filter(|t| *t > 0.0)?;
        Some(100.0 - remaining.as_f64()? / total * 100.0)
    });
    let most = used.fold(None, |m: Option<f64>, u| Some(m.map_or(u, |m| m.max(u))));
    match most {
        Some(u) => Ok(Some(month_window(
            u,
            reset_at(body, "limited_user_reset_date"),
        ))),
        None if left.is_empty() => Ok(None),
        None => Err(unknown_shape()),
    }
}
