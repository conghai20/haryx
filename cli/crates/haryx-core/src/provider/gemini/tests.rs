//! The Gemini account store against a sandboxed home and an in-memory Keychain.

use super::*;
use crate::credentials::test_support::Sandbox;

fn store(sb: &Sandbox) -> GeminiStore {
    let mut env = sb.env.clone();
    env.haryx_home = Some(sb.store_root().into_os_string());
    GeminiStore::new(&env, sb.home(), sb.keychain.clone(), sb.tunables).unwrap()
}

fn key(k: &str) -> NewAccount {
    NewAccount::ApiKey { key: k.into() }
}

#[test]
fn adds_numbers_and_hides_the_key() {
    let sb = Sandbox::linux();
    let s = store(&sb);
    let a = s
        .add(key("AIzaSyExampleKey0001"), Some("work"), 10)
        .unwrap();
    let b = s
        .add(
            NewAccount::Vertex {
                vertex: Vertex {
                    project: "my-proj".into(),
                    location: "us-central1".into(),
                },
                key: None,
            },
            None,
            11,
        )
        .unwrap();
    assert_eq!((a.num, b.num), (1, 2));
    assert_eq!(a.key_hint.as_deref(), Some("0001"));
    assert_eq!(b.credential, Kind::Vertex);
    let registry = std::fs::read_to_string(s.root().join("accounts.json")).unwrap();
    assert!(
        !registry.contains("AIzaSyExampleKey0001"),
        "no secret in the registry"
    );
    let (list, active) = s.list().unwrap();
    assert_eq!((list.len(), active), (2, None));
}

#[test]
fn resolves_by_number_or_alias_and_refuses_duplicates() {
    let sb = Sandbox::linux();
    let s = store(&sb);
    s.add(key("k-one-1234"), Some("Work"), 1).unwrap();
    assert_eq!(s.resolve("1").unwrap().num, 1);
    assert_eq!(s.resolve("work").unwrap().num, 1);
    assert!(s.resolve("nope").is_err());
    assert!(s.add(key("k-two-5678"), Some("WORK"), 2).is_err());
    assert!(
        s.add(key("k-two-5678"), Some("3"), 2).is_err(),
        "numeric alias"
    );
    assert!(s.add(key("has space"), None, 2).is_err());
    assert!(s.add(key("quote\"d"), None, 2).is_err());
    let renamed = s.set_alias("1", Some("home")).unwrap();
    assert_eq!(renamed.alias.as_deref(), Some("home"));
    assert_eq!(s.set_alias("home", None).unwrap().alias, None);
}

#[test]
fn switch_writes_the_default_env_and_settings_and_keeps_the_users_lines() {
    let sb = Sandbox::linux();
    let s = store(&sb);
    let dot = sb.home().join(".gemini");
    std::fs::create_dir_all(&dot).unwrap();
    std::fs::write(dot.join(".env"), "MY_VAR=1\n").unwrap();
    std::fs::write(dot.join("settings.json"), r#"{"theme":"GitHub"}"#).unwrap();
    s.add(key("key-aaaa"), Some("a"), 1).unwrap();
    s.add(
        NewAccount::Vertex {
            vertex: Vertex {
                project: "p1".into(),
                location: "europe-west4".into(),
            },
            key: Some("express-key".into()),
        },
        Some("v"),
        2,
    )
    .unwrap();

    s.switch("a", 100).unwrap();
    let env = std::fs::read_to_string(dot.join(".env")).unwrap();
    assert!(env.contains("MY_VAR=1") && env.contains("GEMINI_API_KEY=key-aaaa"));
    let settings = std::fs::read_to_string(dot.join("settings.json")).unwrap();
    assert!(settings.contains("gemini-api-key") && settings.contains("GitHub"));

    s.switch("v", 200).unwrap();
    let env = std::fs::read_to_string(dot.join(".env")).unwrap();
    assert!(!env.contains("key-aaaa"), "the old key is gone");
    assert!(env.contains("GOOGLE_CLOUD_PROJECT=p1") && env.contains("GOOGLE_API_KEY=express-key"));
    assert!(
        std::fs::read_to_string(dot.join("settings.json"))
            .unwrap()
            .contains("vertex-ai")
    );
    assert_eq!(s.list().unwrap().1, Some(2));
    assert_eq!(s.switches(), vec![(100, 1), (200, 2)]);
}

#[test]
fn removing_the_active_account_takes_its_key_out_of_use() {
    let sb = Sandbox::linux();
    let s = store(&sb);
    s.add(key("key-bbbb"), None, 1).unwrap();
    s.switch("1", 5).unwrap();
    let (home, _) = home::prepare(&s, &s.resolve("1").unwrap()).unwrap();
    assert!(home.exists());

    s.remove("1").unwrap();
    let env = std::fs::read_to_string(sb.home().join(".gemini").join(".env")).unwrap();
    assert!(!env.contains("key-bbbb"));
    assert!(!home.exists());
    assert_eq!(s.list().unwrap(), (Vec::new(), None));
    let (stored, _) = s
        .secrets
        .read_account_credentials_ex("1", SECRET_LABEL, false);
    assert!(stored.is_empty(), "the secret is deleted");
}

#[test]
fn a_run_gets_its_own_home_with_the_users_shared_items() {
    let sb = Sandbox::linux();
    let s = store(&sb);
    let dot = sb.home().join(".gemini");
    std::fs::create_dir_all(dot.join("extensions")).unwrap();
    std::fs::write(dot.join("GEMINI.md"), "be brief").unwrap();
    std::fs::write(dot.join("settings.json"), r#"{"mcpServers":{"x":{}}}"#).unwrap();
    let account = s.add(key("key-cccc"), None, 1).unwrap();

    let (home, warnings) = home::prepare(&s, &account).unwrap();
    assert!(warnings.is_empty());
    let own = home.join(".gemini");
    assert!(fsutil::is_link(&own.join("extensions")));
    assert_eq!(
        std::fs::read_to_string(own.join("GEMINI.md")).unwrap(),
        "be brief"
    );
    let settings = std::fs::read_to_string(own.join("settings.json")).unwrap();
    assert!(settings.contains("mcpServers") && settings.contains("gemini-api-key"));

    let set = home::run_env(&s, &account, &home).unwrap();
    assert!(
        set.iter()
            .any(|(k, v)| k == "GEMINI_API_KEY" && v == "key-cccc")
    );
    assert!(
        set.iter()
            .any(|(k, v)| k == "GEMINI_CLI_HOME" && *v == home.as_os_str())
    );
    assert!(home::AUTH_VARS.contains(&"GOOGLE_API_KEY"));
    // A second run reuses the home and does not trip over its own links.
    assert!(home::prepare(&s, &account).is_ok());
}

#[test]
fn settings_it_cannot_read_still_let_a_run_start() {
    let sb = Sandbox::linux();
    let s = store(&sb);
    let dot = sb.home().join(".gemini");
    std::fs::create_dir_all(&dot).unwrap();
    std::fs::write(dot.join("settings.json"), "// mine\n{}").unwrap();
    let account = s.add(key("key-dddd"), None, 1).unwrap();
    let (_, warnings) = home::prepare(&s, &account).unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(
        s.switch("1", 1).is_err(),
        "switch never rewrites a file it cannot round-trip"
    );
}

#[test]
fn a_vertex_project_without_a_key_never_reads_the_keychain() {
    let sb = Sandbox::macos();
    let s = store(&sb);
    let account = s
        .add(
            NewAccount::Vertex {
                vertex: Vertex {
                    project: "p".into(),
                    location: "us-east1".into(),
                },
                key: None,
            },
            None,
            1,
        )
        .unwrap();
    sb.keychain.fail_all();
    let vars = s.env_vars(&account).unwrap();
    assert!(vars.iter().all(|(k, _)| k != "GOOGLE_API_KEY"));
    assert!(vars.contains(&("GOOGLE_CLOUD_PROJECT".into(), "p".into())));
}

#[test]
fn keys_go_to_the_keychain_on_macos() {
    let sb = Sandbox::macos();
    let s = store(&sb);
    s.add(key("mac-key-9999"), None, 1).unwrap();
    assert!(
        sb.keychain
            .data
            .lock()
            .unwrap()
            .iter()
            .any(|((service, _), v)| service == SECRET_SERVICE && v == "mac-key-9999")
    );
}

#[test]
fn a_refused_secret_delete_leaves_everything_as_it_was() {
    let sb = Sandbox::macos();
    let s = store(&sb);
    s.add(key("key-eeee"), None, 1).unwrap();
    s.switch("1", 1).unwrap();
    sb.keychain.fail_all();
    assert!(s.remove("1").is_err());
    let env = std::fs::read_to_string(sb.home().join(".gemini").join(".env")).unwrap();
    assert!(env.contains("key-eeee"), "the default still works");
    assert_eq!(s.list().unwrap().1, Some(1));
}
