//! Pins `list --json` to `packages/contracts/haryx/accounts-{grok,copilot,zed}.json`. Regenerate
//! with `UPDATE_CONTRACTS=1 cargo test -p haryx-core swap::listing`.

use std::collections::BTreeMap;

use serde_json::Value;

use super::*;
use crate::provider::swap::tool::{Credential, UsageWindow};

const CONTRACTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../packages/contracts");
const READ_AT: i64 = 1_795_990_000;
const MONTH_END: i64 = 1_798_761_600;
const DAY_S: i64 = 86_400;

fn account(num: i64, email: Option<&str>, credential: Credential) -> Account {
    Account {
        num,
        alias: None,
        identity: format!("id-{num}"),
        email: email.map(str::to_owned),
        plan: None,
        credential,
        key_hint: (credential == Credential::ApiKey).then(|| "wxyz".into()),
        rev: 1,
        signed_in: true,
        added_at: 0,
    }
}

fn month(plan: &str, pct: f64) -> Usage {
    Usage {
        plan: Some(plan.into()),
        windows: vec![UsageWindow {
            kind: "month",
            utilization: pct,
            resets_at: Some(MONTH_END),
            period_s: Some(31 * DAY_S),
        }],
        read_at: READ_AT,
    }
}

/// The sample `list --json` of each provider, as the fixtures hold it.
pub(crate) fn sample(provider: Provider) -> Value {
    let mut usage = BTreeMap::new();
    let (accounts, follows): (Vec<Account>, &[&str]) = match provider {
        Provider::Grok => {
            let mut a = account(1, Some("alice@example.com"), Credential::Oauth);
            a.alias = Some("home".into());
            usage.insert(1, Ok(month("SuperGrok", 42.0)));
            (vec![a, account(2, None, Credential::ApiKey)], &["cli"])
        }
        Provider::Copilot => {
            let a = account(1, Some("octocat"), Credential::Oauth);
            let mut b = account(2, Some("hubot"), Credential::Oauth);
            b.signed_in = false;
            usage.insert(1, Ok(month("Copilot Pro", 12.5)));
            usage.insert(2, Err("GitHub refused the sign-in (401)".to_owned()));
            (vec![a, b], &["cli"])
        }
        Provider::Zed => {
            let mut b = account(2, Some("5151"), Credential::Oauth);
            b.alias = Some("work".into());
            (
                vec![account(1, Some("4242"), Credential::Oauth), b],
                &["app"],
            )
        }
        Provider::Kiro => {
            let mut a = account(1, Some("dev@example.com"), Credential::Oauth);
            a.alias = Some("work".into());
            usage.insert(1, Ok(month("KIRO PRO", 61.0)));
            let b = account(2, Some("home@example.com"), Credential::Oauth);
            usage.insert(2, Ok(month("KIRO FREE", 8.0)));
            (vec![a, b], &["app", "cli"])
        }
        _ => unreachable!("not a swap provider"),
    };
    let view = ListView {
        provider,
        active: Some(1),
        follows,
        usage: &usage,
        auto: crate::provider::swap::autoswitch::supported(provider).then(|| {
            crate::provider::swap::autoswitch::Settings {
                auto_switch: provider == Provider::Grok,
                ..Default::default()
            }
        }),
    };
    list_json(&accounts, &view)
}

fn fixture(name: &str) -> (String, Value) {
    let path = format!("{CONTRACTS}/haryx/{name}");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    (path, serde_json::from_str(&text).unwrap_or(Value::Null))
}

#[test]
fn list_json_matches_the_contracts() {
    for p in [
        Provider::Grok,
        Provider::Copilot,
        Provider::Zed,
        Provider::Kiro,
    ] {
        let built = sample(p);
        let (path, pinned) = fixture(&format!("accounts-{}.json", p.name()));
        if std::env::var_os("UPDATE_CONTRACTS").is_some() {
            let text = serde_json::to_string_pretty(&built).unwrap() + "\n";
            std::fs::write(&path, text).unwrap();
            continue;
        }
        assert_eq!(built, pinned, "{path} drifted from list --json");
    }
}

#[test]
fn only_the_active_account_follows_and_zed_has_no_plan_or_usage() {
    let zed = sample(Provider::Zed);
    assert_eq!(zed["accounts"][0]["follows"], serde_json::json!(["app"]));
    assert_eq!(zed["accounts"][1]["follows"], serde_json::json!([]));
    for a in zed["accounts"].as_array().unwrap() {
        assert!(a["plan"].is_null() && a["usage"].is_null());
    }
    let grok = sample(Provider::Grok);
    assert_eq!(grok["accounts"][1]["credential"], "api_key");
    assert_eq!(grok["accounts"][1]["keyHint"], "wxyz");
    assert_eq!(grok["accounts"][0]["plan"], "SuperGrok");
}
