//! `haryx ai accounts --json`: every provider's accounts in one shape, so the apps draw them alike
//! (plan: `docs/unified-ai-dashboard-plan.md`, contract: `packages/contracts/haryx/accounts-all.json`).
//!
//! Each provider's own `list --json` stays the source: this module only maps it. Every account gets
//! the common fields (`id`, `label`, `windows`, …) and keeps its provider's original object in
//! `extras`, so an app can still use what only that provider has (Claude's groups, Codex's key
//! hint). A provider that failed to read keeps its place with `error` set and no accounts.

use serde_json::{Map, Value, json};

use super::Provider;

/// What a provider supports, so an app shows the actions and pages that apply without knowing the
/// provider.
fn supports(p: Provider) -> Value {
    let (switch, sessions, auto_switch, wake, mappings, profiles) = match p {
        Provider::Claude => (true, true, true, true, true, true),
        Provider::Gemini => (true, false, false, false, false, false),
        // Antigravity has no live sign-in to switch: `run` picks the account per session.
        Provider::Antigravity => (false, false, true, false, false, false),
        Provider::Codex => (true, true, true, false, false, false),
        // Grok and Copilot switch on their usage (`swap/autoswitch.rs`); Zed has no usage HaryX
        // may read, so nothing to switch on.
        Provider::Grok | Provider::Copilot | Provider::Kiro => {
            (true, false, true, false, false, false)
        }
        Provider::Zed => (true, false, false, false, false, false),
    };
    json!({
        "switch": switch,
        "sessions": sessions,
        "autoSwitch": auto_switch,
        "wake": wake,
        "mappings": mappings,
        "profiles": profiles,
    })
}

/// One provider's read: its `list --json` envelope, and for Antigravity its `usage --json` rows.
pub struct Read {
    pub provider: Provider,
    pub list: Result<Value, String>,
    pub usage: Option<Value>,
}

/// The whole feed, providers in `reads` order.
pub fn build(reads: &[Read]) -> Value {
    let mut providers = Vec::new();
    let mut accounts = Vec::new();
    for read in reads {
        let p = read.provider;
        let (envelope, error) = match &read.list {
            Ok(v) => (v.clone(), None),
            Err(e) => (Value::Null, Some(json!({ "message": e }))),
        };
        let rows = envelope["accounts"].as_array().cloned().unwrap_or_default();
        let quotas = quota_rows(read.usage.as_ref());
        accounts.extend(rows.iter().map(|a| account(p, a, &quotas)));
        providers.push(json!({
            "id": p.name(),
            "name": p.label(),
            "active": active(p, &envelope),
            "autoSwitch": auto_switch(p, &envelope),
            "supports": supports(p),
            "error": error,
            "extras": envelope_extras(&envelope),
        }));
    }
    json!({ "schemaVersion": 1, "providers": providers, "accounts": accounts })
}

fn active(p: Provider, envelope: &Value) -> Value {
    match p {
        Provider::Claude => envelope["activeAccountNumber"].clone(),
        _ => envelope["active"].clone(),
    }
}

/// `{on, threshold}` where the provider reports it in its list, else null (Claude's and Codex's
/// settings come from their own `auto` commands).
fn auto_switch(p: Provider, envelope: &Value) -> Value {
    match (p, envelope["autoSwitch"].as_bool()) {
        (Provider::Antigravity, Some(on)) => json!({ "on": on, "threshold": null }),
        (Provider::Grok | Provider::Copilot | Provider::Kiro, Some(on)) => {
            json!({ "on": on, "threshold": envelope["threshold"].as_f64() })
        }
        _ => Value::Null,
    }
}

/// The envelope without its accounts: what a provider reports about all of them (Claude's
/// `rotation` and `unclaimedCredentials`).
fn envelope_extras(envelope: &Value) -> Value {
    let Some(obj) = envelope.as_object() else {
        return Value::Null;
    };
    let rest: Map<String, Value> = obj
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "accounts" | "schemaVersion" | "provider"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Value::Object(rest)
}

/// Antigravity's `usage --json` rows by account number.
fn quota_rows(usage: Option<&Value>) -> Vec<(i64, Value)> {
    usage
        .and_then(|u| u["accounts"].as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| Some((r["num"].as_i64()?, r.clone())))
                .collect()
        })
        .unwrap_or_default()
}

fn str_or_null(v: &Value) -> Value {
    v.as_str()
        .filter(|s| !s.is_empty())
        .map_or(Value::Null, |s| json!(s))
}

fn account(p: Provider, a: &Value, quotas: &[(i64, Value)]) -> Value {
    let num = if p == Provider::Claude {
        a["number"].as_i64()
    } else {
        a["num"].as_i64()
    }
    .unwrap_or(0);
    let alias = str_or_null(&a["alias"]);
    let email = str_or_null(&a["email"]);
    let key_hint = str_or_null(&a["keyHint"]);
    let label = alias
        .as_str()
        .or(email.as_str())
        .map(str::to_owned)
        .or_else(|| key_hint.as_str().map(|h| format!("Key …{h}")))
        .unwrap_or_else(|| format!("Account {num}"));
    let quota = quotas.iter().find(|(n, _)| *n == num).map(|(_, q)| q);
    let (windows, usage_error) = match p {
        Provider::Claude => claude_windows(a),
        Provider::Codex => (codex_windows(&a["usage"]), Value::Null),
        Provider::Antigravity => antigravity_windows(quota),
        Provider::Gemini => (Vec::new(), Value::Null),
        Provider::Grok | Provider::Copilot | Provider::Zed | Provider::Kiro => swap_windows(a),
    };
    json!({
        "id": format!("{}:{num}", p.name()),
        "provider": p.name(),
        "num": num,
        "alias": alias,
        "email": email,
        "label": label,
        "plan": plan(p, a),
        "credential": str_or_null(&a["credential"]),
        "keyHint": key_hint,
        "active": a["active"].as_bool().unwrap_or(false),
        "signedIn": signed_in(p, a),
        "disabled": a["disabled"].as_bool().unwrap_or(false),
        "windows": windows,
        "usageError": usage_error,
        "extras": a,
    })
}

fn plan(p: Provider, a: &Value) -> Value {
    match p {
        Provider::Claude => str_or_null(&a["plan"]["label"]),
        _ => str_or_null(&a["plan"]),
    }
}

fn signed_in(p: Provider, a: &Value) -> bool {
    match p {
        Provider::Claude => !matches!(
            a["usageStatus"].as_str(),
            Some("relogin_required" | "token_expired")
        ),
        _ => a["signedIn"].as_bool().unwrap_or(true),
    }
}

const WINDOWS: [(&str, &str); 2] = [("fiveHour", "5-hour"), ("sevenDay", "Week")];

fn window(kind: &str, label: &str, pct: Option<f64>, w: &Value, extra: Value) -> Option<Value> {
    let mut out = json!({
        "kind": kind,
        "label": label,
        "pct": pct?,
        "resetsAt": str_or_null(&w["resetsAt"]),
        "expectedPct": w["expectedPct"].as_f64(),
        "projectedExhaustionAt": str_or_null(&w["projectedExhaustionAt"]),
        "willLastToReset": w["willLastToReset"].as_bool(),
    });
    if let (Some(out), Some(extra)) = (out.as_object_mut(), extra.as_object()) {
        out.extend(extra.clone());
    }
    Some(out)
}

/// Claude: the live reading, else the last good one marked `stale`; the status explains a gap.
fn claude_windows(a: &Value) -> (Vec<Value>, Value) {
    let status = a["usageStatus"].as_str().unwrap_or("unavailable");
    let (usage, read_at, stale) = if a["usage"].is_object() {
        (&a["usage"], &a["usageFetchedAt"], false)
    } else {
        (&a["lastGoodUsage"], &a["lastGoodFetchedAt"], true)
    };
    let windows = WINDOWS
        .iter()
        .filter_map(|(kind, label)| {
            let w = &usage[*kind];
            let extra = json!({ "readAt": str_or_null(read_at), "stale": stale });
            window(kind, label, w["pct"].as_f64(), w, extra)
        })
        .collect();
    let error = match status {
        "ok" | "api_key" => Value::Null,
        _ => a["usageError"]
            .as_str()
            .map_or_else(|| json!(status), |e| json!(e)),
    };
    (windows, error)
}

fn codex_windows(usage: &Value) -> Vec<Value> {
    WINDOWS
        .iter()
        .filter_map(|(kind, label)| {
            let w = &usage[*kind];
            let extra = json!({ "readAt": str_or_null(&w["readAt"]), "stale": false });
            window(kind, label, w["utilization"].as_f64(), w, extra)
        })
        .collect()
}

/// The swap providers (`swap/usage.rs`): `day`, `week`, `month` or `period` windows.
fn swap_windows(a: &Value) -> (Vec<Value>, Value) {
    let windows = a["usage"]["windows"]
        .as_array()
        .map(|ws| {
            ws.iter()
                .filter_map(|w| {
                    let kind = w["kind"].as_str()?;
                    let label = match kind {
                        "day" => "Day",
                        "week" => "Week",
                        "month" => "Month",
                        _ => "Period",
                    };
                    let extra = json!({ "readAt": str_or_null(&w["readAt"]), "stale": false });
                    window(kind, label, w["utilization"].as_f64(), w, extra)
                })
                .collect()
        })
        .unwrap_or_default();
    (windows, str_or_null(&a["usageError"]))
}

/// Antigravity: one window per model group and window, as used (not left) percent.
fn antigravity_windows(row: Option<&Value>) -> (Vec<Value>, Value) {
    let Some(row) = row else {
        return (Vec::new(), Value::Null);
    };
    let windows = row["quota"]
        .as_array()
        .map(|q| {
            q.iter()
                .filter_map(|b| {
                    let left = b["remainingFraction"].as_f64()?;
                    let group = b["group"].as_str().unwrap_or("Models");
                    let (kind, span) = match b["window"].as_str().unwrap_or("") {
                        "5h" => ("fiveHour", "5-hour"),
                        "weekly" => ("sevenDay", "Week"),
                        other => ("other", other),
                    };
                    let pct = ((1.0 - left) * 1000.0).round() / 10.0;
                    let reset = json!({ "resetsAt": b["resetTime"] });
                    let extra = json!({ "group": group, "readAt": null, "stale": false });
                    window(kind, &format!("{group} · {span}"), Some(pct), &reset, extra)
                })
                .collect()
        })
        .unwrap_or_default();
    (windows, str_or_null(&row["error"]))
}

#[cfg(test)]
mod tests;
