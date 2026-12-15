use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::provider::swap::live::keychain::{KeychainEntry, KeychainOps, MemoryKeychain};

const TOKEN_A: &str = "gho_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TOKEN_B: &str = "gho_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// GitHub, answering from fixed bodies by path; counts calls; fails on an unknown path.
struct FakeGitHub {
    user: Value,
    copilot: Value,
    calls: AtomicUsize,
}

impl FakeGitHub {
    fn new(user: Value, copilot: Value) -> Arc<Self> {
        Arc::new(FakeGitHub {
            user,
            copilot,
            calls: AtomicUsize::new(0),
        })
    }
}

impl GitHubApi for FakeGitHub {
    fn get(&self, path: &str, token: &str) -> Result<Value> {
        assert!(token.starts_with("gho_"));
        self.calls.fetch_add(1, Ordering::SeqCst);
        match path {
            "/user" => Ok(self.user.clone()),
            "/copilot_internal/user" => Ok(self.copilot.clone()),
            other => Err(Error::Credential(format!("unexpected {other}"))),
        }
    }
}

fn item() -> Item {
    Item::MacGeneric {
        service: SERVICE.into(),
    }
}

struct Setup {
    dir: TempDir,
    ops: Arc<MemoryKeychain>,
    api: Arc<FakeGitHub>,
}

impl Setup {
    fn new() -> Self {
        Setup {
            dir: TempDir::new().unwrap(),
            ops: Arc::new(MemoryKeychain::default()),
            api: FakeGitHub::new(json!({"login": "octocat"}), json!({})),
        }
    }

    fn tool(&self, with_keychain: bool) -> Copilot {
        let keychain =
            with_keychain.then(|| LiveKeychain::new(self.ops.clone(), item(), "copilot"));
        Copilot::new(self.dir.path().into(), keychain, self.api.clone(), None)
    }

    fn config_path(&self) -> PathBuf {
        self.dir.path().join("config.json")
    }

    fn write_config(&self, text: &str) {
        std::fs::write(self.config_path(), text).unwrap();
    }

    fn config(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.config_path()).unwrap()).unwrap()
    }

    fn sign_in(&self, account: &str, token: &str) {
        let entry = KeychainEntry {
            account: account.into(),
            password: token.into(),
        };
        self.ops.store(&item(), &entry).unwrap();
    }

    fn live_password(&self) -> Option<String> {
        self.ops.find(&item()).unwrap().map(|e| e.password)
    }
}

#[test]
fn reads_the_keychain_item_with_its_own_account_name() {
    let s = Setup::new();
    s.write_config(r#"{ "firstLaunchAt": 1, "loggedInUsers": ["octocat"] }"#);
    s.sign_in("https://github.com:octocat", TOKEN_A);
    let tool = s.tool(true);

    let live = tool.read_live().unwrap().unwrap();
    let id = tool.identity(&live).unwrap();

    assert_eq!(id.key, "github.com:octocat");
    assert_eq!(id.email.as_deref(), Some("octocat"));
    assert_eq!(id.credential, Credential::Oauth);
    // The login came from the account name: no network.
    assert_eq!(s.api.calls.load(Ordering::SeqCst), 0);
    let saved = Saved::parse(live.expose()).unwrap();
    assert_eq!(
        saved.keychain.unwrap().account,
        "https://github.com:octocat"
    );
    assert_eq!(saved.config["loggedInUsers"], json!(["octocat"]));
    assert!(!saved.config.contains_key("firstLaunchAt"));
}

#[test]
fn signed_out_reads_none() {
    let s = Setup::new();
    s.write_config(r#"{"firstLaunchAt": 1}"#);
    assert!(s.tool(true).read_live().unwrap().is_none());
    assert!(s.tool(true).read_live().unwrap().is_none());
}

#[test]
fn an_account_name_without_a_login_asks_github_once() {
    let s = Setup::new();
    s.sign_in("copilot", TOKEN_A);
    let tool = s.tool(true);
    let live = tool.read_live().unwrap().unwrap();

    let first = tool.identity(&live).unwrap();
    let again = tool.identity(&live).unwrap();

    assert_eq!(first.key, "github.com:octocat");
    assert_eq!(first, again);
    assert_eq!(s.api.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_switch_writes_the_parked_account_under_its_own_name_and_users() {
    let s = Setup::new();
    s.write_config(
        "// Copilot state\n{\n  \"trustedFolders\": [\"/src\"],\n  \"loggedInUsers\": [\"alice\"],\n}\n",
    );
    s.sign_in("https://github.com:alice", TOKEN_A);
    let tool = s.tool(true);
    let alice = tool.read_live().unwrap().unwrap();
    let bob = Saved {
        keychain: Some(KeychainEntry {
            account: "https://github.com:bob".into(),
            password: TOKEN_B.into(),
        }),
        config: serde_json::from_value(
            json!({"loggedInUsers": ["bob"], "lastLoggedInUser": "bob"}),
        )
        .unwrap(),
    };

    tool.write_live(&Secret::new(bob.to_text())).unwrap();

    let entry = s.ops.find(&item()).unwrap().unwrap();
    assert_eq!(entry.account, "https://github.com:bob");
    assert_eq!(entry.password, TOKEN_B);
    let config = s.config();
    assert_eq!(config["trustedFolders"], json!(["/src"]));
    assert_eq!(config["loggedInUsers"], json!(["bob"]));
    assert_eq!(config["lastLoggedInUser"], json!("bob"));
    assert_eq!(
        tool.identity(&tool.read_live().unwrap().unwrap())
            .unwrap()
            .key,
        "github.com:bob"
    );

    // And back: alice's own users and name return, every other key kept.
    tool.write_live(&alice).unwrap();
    assert_eq!(tool.read_live().unwrap().unwrap(), alice);
    assert!(s.config().get("lastLoggedInUser").is_none());
    assert_eq!(s.config()["trustedFolders"], json!(["/src"]));
}

#[test]
fn several_signed_in_accounts_stop_a_switch() {
    let s = Setup::new();
    s.write_config(r#"{"loggedInUsers": ["alice", "bob"]}"#);
    s.sign_in("https://github.com:alice", TOKEN_A);

    let err = s.tool(true).read_live().unwrap_err();

    assert!(matches!(err, Error::Switch(_)));
    assert!(err.to_string().contains("2 accounts"));
}

#[test]
fn plaintext_sign_in_without_a_keychain_round_trips() {
    let s = Setup::new();
    let token_key = "copilotTokens";
    s.write_config(&format!(
        r#"{{ /* kept */ "theme": "dark", "loggedInUsers": ["alice"],
             "{token_key}": {{ "https://github.com:alice": "{TOKEN_A}" }} }}"#
    ));
    let tool = s.tool(false);
    let alice = tool.read_live().unwrap().unwrap();
    assert_eq!(tool.identity(&alice).unwrap().key, "github.com:alice");

    tool.clear_live().unwrap();
    assert!(tool.read_live().unwrap().is_none());
    assert_eq!(s.config(), json!({"theme": "dark"}));

    tool.write_live(&alice).unwrap();
    assert_eq!(tool.read_live().unwrap().unwrap(), alice);
    assert_eq!(s.config()["theme"], json!("dark"));
    assert_eq!(
        s.config()[token_key]["https://github.com:alice"],
        json!(TOKEN_A)
    );
}

#[test]
fn a_plaintext_sign_in_written_over_a_keychain_one_removes_the_item() {
    let s = Setup::new();
    s.sign_in("https://github.com:alice", TOKEN_A);
    let tool = s.tool(true);
    let bob = Saved {
        keychain: None,
        config: serde_json::from_value(json!({"tokens": {"github.com:bob": TOKEN_B}})).unwrap(),
    };

    tool.write_live(&Secret::new(bob.to_text())).unwrap();

    assert_eq!(s.live_password(), None);
    assert_eq!(
        tool.identity(&tool.read_live().unwrap().unwrap())
            .unwrap()
            .key,
        "github.com:bob"
    );
}

#[test]
fn a_keychain_sign_in_cannot_land_where_there_is_no_keychain() {
    let s = Setup::new();
    s.sign_in("https://github.com:alice", TOKEN_A);
    let alice = s.tool(true).read_live().unwrap().unwrap();

    let err = s.tool(false).write_live(&alice).unwrap_err();

    assert!(matches!(err, Error::CredentialWrite(_)));
}

#[test]
fn clear_removes_the_item_and_the_users_and_keeps_the_rest() {
    let s = Setup::new();
    s.write_config(r#"{"trustedFolders": [], "loggedInUsers": ["alice"]}"#);
    s.sign_in("https://github.com:alice", TOKEN_A);
    let tool = s.tool(true);

    tool.clear_live().unwrap();

    assert_eq!(s.live_password(), None);
    assert_eq!(s.config(), json!({"trustedFolders": []}));
    tool.forget_previous().unwrap();
}

#[test]
fn text_that_is_not_a_copilot_sign_in_has_no_identity() {
    let tool = Setup::new().tool(true);
    for text in [
        "",
        "{}",
        r#"{"config": {"theme": "dark"}}"#,
        r#"{"account": "a", "password": ""}"#,
    ] {
        assert!(tool.identity(&Secret::new(text)).is_err(), "{text}");
    }
}

#[test]
fn a_secret_carries_no_token_in_errors_or_debug() {
    let s = Setup::new();
    s.sign_in("https://github.com:alice", TOKEN_A);
    let live = s.tool(true).read_live().unwrap().unwrap();
    assert!(!format!("{live:?}").contains("gho_"));
    let err = several_accounts(3).to_string();
    assert!(!err.contains("gho_"));
}

#[test]
fn the_first_token_variable_set_is_warned_about() {
    assert_eq!(env_token_var(|_| false), None);
    assert_eq!(
        env_token_var(|n| n != "COPILOT_GITHUB_TOKEN"),
        Some("GH_TOKEN")
    );
    assert_eq!(env_token_var(|_| true), Some("COPILOT_GITHUB_TOKEN"));

    let s = Setup::new();
    assert!(s.tool(true).warnings().is_empty());
    let warned = Copilot::new(
        s.dir.path().into(),
        None,
        s.api.clone(),
        Some("GITHUB_TOKEN"),
    );
    let warnings = warned.warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].starts_with("GITHUB_TOKEN is set"));
}

#[test]
fn the_tool_signs_in_with_copilot_login_and_warns_about_copilot_sessions() {
    let tool = Setup::new().tool(true);
    assert_eq!(tool.provider(), Provider::Copilot);
    assert_eq!(
        tool.sign_in(),
        SignIn::Command(vec!["copilot".into(), "login".into()])
    );
    assert_eq!(tool.cli_processes(), &["copilot"]);
    assert_eq!(tool.follows(), &["cli"]);
}

#[test]
fn account_names_read_as_host_and_login() {
    assert_eq!(
        host_login("https://github.com:octocat"),
        Some(("github.com".into(), "octocat".into()))
    );
    assert_eq!(
        host_login("https://example.ghe.com/:mona-lisa"),
        Some(("example.ghe.com".into(), "mona-lisa".into()))
    );
    for name in [
        "octocat",
        "https://github.com:",
        ":octocat",
        "github.com:not a login",
    ] {
        assert_eq!(host_login(name), None, "{name}");
    }
}

mod usage {
    use super::*;
    use crate::provider::swap::copilot::github::parse_usage;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn premium_requests_are_a_month_window() {
        let body = json!({
            "copilot_plan": "individual",
            "quota_reset_date": "2027-01-01",
            "quota_snapshots": {
                "chat": {"unlimited": true},
                "premium_interactions": {
                    "entitlement": 300, "remaining": 262.5, "percent_remaining": 87.5,
                    "unlimited": false, "overage_permitted": false
                }
            }
        });

        let u = parse_usage(&body, NOW).unwrap();

        assert_eq!(u.plan.as_deref(), Some("individual"));
        assert_eq!(u.windows.len(), 1);
        assert_eq!(u.windows[0].kind, "month");
        assert!((u.windows[0].utilization - 12.5).abs() < 1e-9);
        assert_eq!(u.windows[0].resets_at, Some(1_798_761_600));
        assert_eq!(u.read_at, NOW);
    }

    #[test]
    fn remaining_over_entitlement_when_no_percent() {
        let body = json!({"quota_snapshots": {"premium_interactions":
            {"entitlement": 50, "remaining": 40}}});
        let u = parse_usage(&body, NOW).unwrap();
        assert!((u.windows[0].utilization - 20.0).abs() < 1e-9);
    }

    #[test]
    fn unlimited_premium_requests_have_no_window() {
        let body = json!({"copilot_plan": "enterprise",
            "quota_snapshots": {"premium_interactions": {"unlimited": true}}});
        let u = parse_usage(&body, NOW).unwrap();
        assert_eq!(u.plan.as_deref(), Some("enterprise"));
        assert!(u.windows.is_empty());
    }

    #[test]
    fn the_free_tier_shows_its_most_used_limit() {
        let body = json!({
            "copilot_plan": "free",
            "limited_user_reset_date": "2027-01-01T00:00:00Z",
            "limited_user_quotas": {"chat": 25, "completions": 1800},
            "monthly_quotas": {"chat": 50, "completions": 2000}
        });
        let u = parse_usage(&body, NOW).unwrap();
        assert!((u.windows[0].utilization - 50.0).abs() < 1e-9);
        assert_eq!(u.windows[0].resets_at, Some(1_798_761_600));
    }

    #[test]
    fn an_unknown_shape_is_an_error_not_a_guess() {
        for body in [
            json!({}),
            json!({"quota_snapshots": {"premium_interactions": {"what": 1}}}),
            json!({"limited_user_quotas": {"chat": 1}}),
        ] {
            assert!(parse_usage(&body, NOW).is_err(), "{body}");
        }
    }

    #[test]
    fn usage_calls_copilot_internal_with_the_token() {
        let s = Setup {
            api: FakeGitHub::new(
                json!({}),
                json!({"copilot_plan": "individual", "quota_snapshots":
                    {"premium_interactions": {"percent_remaining": 100.0}}}),
            ),
            ..Setup::new()
        };
        s.sign_in("https://github.com:alice", TOKEN_A);
        let tool = s.tool(true);
        let live = tool.read_live().unwrap().unwrap();
        let u = tool.usage(&live).unwrap().unwrap();
        assert_eq!(u.windows[0].utilization, 0.0);
        assert_eq!(s.api.calls.load(Ordering::SeqCst), 1);
    }
}

/// A keychain whose writes fail.
struct BrokenKeychain;

impl KeychainOps for BrokenKeychain {
    fn find(&self, _item: &Item) -> Result<Option<KeychainEntry>> {
        Ok(None)
    }

    fn store(&self, _item: &Item, _entry: &KeychainEntry) -> Result<()> {
        Err(Error::CredentialWrite("keychain locked".into()))
    }

    fn delete(&self, _item: &Item) -> Result<()> {
        Ok(())
    }
}

#[test]
fn a_failed_keychain_write_leaves_config_json_as_it_was() {
    let s = Setup::new();
    let before = r#"{ "firstLaunchAt": 1, "loggedInUsers": ["octocat"] }"#;
    s.write_config(before);
    let keychain = LiveKeychain::new(Arc::new(BrokenKeychain), item(), "copilot");
    let tool = Copilot::new(s.dir.path().into(), Some(keychain), s.api.clone(), None);
    let mut keys = Config::new();
    keys.insert("loggedInUsers".into(), json!(["hubot"]));
    let other = Saved {
        keychain: Some(KeychainEntry {
            account: "https://github.com:hubot".into(),
            password: TOKEN_B.into(),
        }),
        config: keys,
    };

    let err = tool.write_live(&Secret::new(other.to_text())).unwrap_err();

    assert!(matches!(err, Error::CredentialWrite(_)), "{err:?}");
    assert_eq!(std::fs::read_to_string(s.config_path()).unwrap(), before);
}

#[test]
fn an_enterprise_account_never_sends_its_token_to_github_com() {
    let s = Setup::new();
    s.sign_in("https://ghe.example.com:octocat", TOKEN_A);
    let tool = s.tool(true);
    let live = tool.read_live().unwrap().unwrap();

    let id = tool.identity(&live).unwrap();
    let usage = tool.usage(&live).unwrap_err().to_string();

    assert_eq!(id.key, "ghe.example.com:octocat");
    assert!(usage.contains("Enterprise"), "{usage}");
    assert_eq!(s.api.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn an_enterprise_account_name_without_a_login_does_not_ask_github_com() {
    let s = Setup::new();
    s.sign_in("https://ghe.example.com:not a login", TOKEN_A);
    let tool = s.tool(true);
    let live = tool.read_live().unwrap().unwrap();

    assert!(tool.identity(&live).is_err());
    assert_eq!(s.api.calls.load(Ordering::SeqCst), 0);
}

/// GitHub, refusing every call with `status`.
struct LimitedGitHub {
    status: u16,
    calls: AtomicUsize,
}

impl GitHubApi for LimitedGitHub {
    fn get(&self, _path: &str, _token: &str) -> Result<Value> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(github::http_error(self.status))
    }
}

#[test]
fn a_limited_token_is_not_sent_again_this_run() {
    for status in [403, 429] {
        let s = Setup::new();
        s.sign_in("copilot", TOKEN_A);
        let api = Arc::new(LimitedGitHub {
            status,
            calls: AtomicUsize::new(0),
        });
        let tool = Copilot::new(
            s.dir.path().into(),
            Some(LiveKeychain::new(s.ops.clone(), item(), "copilot")),
            api.clone(),
            None,
        );
        let live = tool.read_live().unwrap().unwrap();

        assert!(tool.identity(&live).is_err());
        let again = tool.usage(&live).unwrap_err().to_string();

        assert_eq!(api.calls.load(Ordering::SeqCst), 1, "HTTP {status}");
        assert!(again.contains("next"), "{again}");
        assert!(!again.contains(TOKEN_A), "{again}");
    }
}
