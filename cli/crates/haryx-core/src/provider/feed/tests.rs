use super::*;

const CONTRACTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../packages/contracts");

fn fixture(path: &str) -> Value {
    let text = std::fs::read_to_string(format!("{CONTRACTS}/{path}")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn reads() -> Vec<Read> {
    let mut claude = fixture("cswap/list.json");
    claude["accounts"][0]["alias"] = json!("work");
    vec![
        Read {
            provider: Provider::Claude,
            list: Ok(claude),
            usage: None,
        },
        Read {
            provider: Provider::Gemini,
            list: Err("Gemini CLI is not installed".into()),
            usage: None,
        },
        Read {
            provider: Provider::Antigravity,
            list: Ok(fixture("haryx/antigravity-list.json")),
            usage: Some(fixture("haryx/antigravity-usage.json")),
        },
        Read {
            provider: Provider::Codex,
            list: Ok(fixture("haryx/accounts-codex.json")),
            usage: None,
        },
    ]
    .into_iter()
    .chain(
        [
            Provider::Grok,
            Provider::Copilot,
            Provider::Zed,
            Provider::Kiro,
        ]
        .map(|p| Read {
            provider: p,
            list: Ok(fixture(&format!("haryx/accounts-{}.json", p.name()))),
            usage: None,
        }),
    )
    .collect()
}

/// The checked-in contract is this module's output for the provider fixtures. Regenerate it with
/// `UPDATE_CONTRACTS=1 cargo test -p haryx-core feed`.
#[test]
fn the_feed_matches_its_contract() {
    let built = build(&reads());
    let path = format!("{CONTRACTS}/haryx/accounts-all.json");
    if std::env::var_os("UPDATE_CONTRACTS").is_some() {
        let text = serde_json::to_string_pretty(&built).unwrap();
        std::fs::write(&path, text + "\n").unwrap();
    }
    assert_eq!(built, fixture("haryx/accounts-all.json"));
}

#[test]
fn every_account_gets_the_common_fields_and_keeps_its_own() {
    let feed = build(&reads());
    let ids: Vec<&str> = feed["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids[0], "claude:1");
    assert!(ids.contains(&"antigravity:2") && ids.contains(&"codex:2"));
    assert!(ids.contains(&"grok:2") && ids.contains(&"copilot:2") && ids.contains(&"zed:2"));
    let claude = &feed["accounts"][0];
    assert_eq!(claude["label"], "work");
    assert_eq!(claude["plan"], "Team");
    assert_eq!(claude["extras"]["organizationName"], "Org");
    let week = &claude["windows"][1];
    assert_eq!(
        (week["kind"].as_str(), week["pct"].as_f64()),
        (Some("sevenDay"), Some(50.0))
    );
    assert_eq!(week["expectedPct"].as_f64(), Some(30.8));
}

#[test]
fn a_failed_provider_keeps_its_place_with_its_error() {
    let feed = build(&reads());
    let gemini = &feed["providers"][1];
    assert_eq!(gemini["id"], "gemini");
    assert_eq!(gemini["error"]["message"], "Gemini CLI is not installed");
    assert_eq!(gemini["supports"]["sessions"], false);
    assert!(
        !feed["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["provider"] == "gemini")
    );
}

#[test]
fn codex_and_antigravity_readings_become_windows() {
    let feed = build(&reads());
    let find = |id: &str| {
        feed["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()
            .clone()
    };
    let codex = find("codex:1");
    assert_eq!(codex["windows"][0]["pct"].as_f64(), Some(40.0));
    assert_eq!(codex["windows"][0]["label"], "5-hour");
    assert_eq!(find("codex:2")["label"], "Key …abcd");

    let agy = find("antigravity:1");
    let weekly = &agy["windows"][0];
    assert_eq!(weekly["label"], "Gemini Models · Week");
    assert_eq!(weekly["pct"].as_f64(), Some(9.0));
    assert_eq!(find("antigravity:2")["usageError"], "not signed in");
    assert_eq!(feed["providers"][2]["autoSwitch"]["on"], true);
}

#[test]
fn swap_providers_map_their_windows_and_supports() {
    let feed = build(&reads());
    let grok = feed["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "grok:1")
        .unwrap();
    assert_eq!(grok["windows"][0]["kind"], "month");
    assert_eq!(grok["windows"][0]["pct"], 42.0);
    let copilot2 = feed["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "copilot:2")
        .unwrap();
    assert!(!copilot2["signedIn"].as_bool().unwrap());
    assert!(copilot2["usageError"].is_string());
    let zed = feed["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "zed")
        .unwrap();
    assert_eq!(zed["supports"]["switch"], true);
    assert_eq!(zed["supports"]["autoSwitch"], false);
}

#[test]
fn grok_and_copilot_report_their_auto_switch_and_zed_none() {
    let feed = build(&reads());
    let provider = |id: &str| {
        feed["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        provider("grok")["autoSwitch"],
        json!({"on": true, "threshold": 95.0})
    );
    assert_eq!(
        provider("copilot")["autoSwitch"],
        json!({"on": false, "threshold": 95.0})
    );
    assert!(provider("zed")["autoSwitch"].is_null());
    // The settings stay in the list's own envelope too, not as a provider extra.
    assert_eq!(provider("grok")["extras"]["autoSwitch"], true);
}
