//! The Kiro adapter against a temporary `~/.aws/sso/cache`, a temporary kiro-cli database and a
//! fake Kiro service (no network).

use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::provider::swap::fake::store;
use crate::provider::swap::refresh::fresh_sign_in;
use crate::provider::swap::switch::{self, Capture, Swap, SwitchOptions};

const NOW: i64 = 1_800_000_000;
const ARN: &str = "arn:aws:codewhisperer:us-east-1:111122223333:profile/P";
const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

/// Kiro's service: `access token -> user id`, and the answer every refresh gets.
#[derive(Default)]
struct FakeKiro {
    users: Mutex<HashMap<String, String>>,
    refresh_answer: Mutex<Option<std::result::Result<Value, RefreshError>>>,
    calls: Mutex<Vec<String>>,
    /// Kiro starting during a refresh and writing its own sign-in: `(file, text)`.
    kiro_writes: Mutex<Option<(PathBuf, String)>>,
}

impl FakeKiro {
    fn user(&self, access: &str, user: &str) {
        self.users
            .lock()
            .unwrap()
            .insert(access.into(), user.into());
    }

    fn answer(&self, a: std::result::Result<Value, RefreshError>) {
        *self.refresh_answer.lock().unwrap() = Some(a);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl KiroApi for FakeKiro {
    fn usage_limits(&self, region: &str, access: &str, profile_arn: &str) -> Result<Value> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("usage {region} {profile_arn}"));
        let user = self.users.lock().unwrap().get(access).cloned();
        let Some(user) = user else {
            return Err(Error::Credential("Kiro refused the sign-in".into()));
        };
        Ok(json!({
            "userInfo": {"userId": user, "email": format!("{user}@example.com")},
            "subscriptionInfo": {"subscriptionTitle": "KIRO PRO"},
            "nextDateReset": NOW + 86_400,
            "usageBreakdownList": [{"currentUsage": 250, "usageLimit": 1000}],
        }))
    }

    fn refresh(&self, url: &str, body: &Value) -> std::result::Result<Value, RefreshError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("refresh {url} {body}"));
        if let Some((path, text)) = self.kiro_writes.lock().unwrap().take() {
            std::fs::write(path, text).unwrap();
        }
        self.refresh_answer
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Err(RefreshError::Transient("no answer".into())))
    }
}

#[derive(Default)]
struct Apps {
    running: AtomicBool,
}

impl AppControl for Apps {
    fn pids(&self, names: &[&str]) -> Vec<u32> {
        if names == KIRO_APP.processes && self.running.load(Ordering::SeqCst) {
            vec![42]
        } else {
            Vec::new()
        }
    }

    fn quit(&self, _app: &AppInfo, _pids: &[u32]) -> Result<()> {
        self.running.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn open(&self, _app: &AppInfo) -> Result<()> {
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }
}

struct Fixture {
    dir: TempDir,
    api: Arc<FakeKiro>,
    apps: Arc<Apps>,
    tool: KiroTool,
}

impl Fixture {
    fn new(with_cli: bool) -> Self {
        let dir = TempDir::new().unwrap();
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let db = dir.path().join("data.sqlite3");
        if with_cli {
            Connection::open(&db)
                .unwrap()
                .execute_batch(
                    "CREATE TABLE auth_kv (key TEXT PRIMARY KEY, value TEXT);
                     INSERT INTO auth_kv VALUES ('kirocli:auth:last-forced-refresh-at', '1');",
                )
                .unwrap();
        }
        let api = Arc::new(FakeKiro::default());
        let apps = Arc::new(Apps::default());
        let tool = KiroTool::at(&cache, &db, api.clone(), apps.clone());
        Fixture {
            dir,
            api,
            apps,
            tool,
        }
    }

    fn cache(&self, name: &str) -> PathBuf {
        self.dir.path().join("cache").join(name)
    }

    fn file(&self, name: &str) -> Option<Value> {
        let text = std::fs::read_to_string(self.cache(name)).ok()?;
        Some(serde_json::from_str(&text).unwrap())
    }

    fn put(&self, name: &str, v: &Value) {
        std::fs::write(self.cache(name), v.to_string()).unwrap();
    }

    fn row(&self, key: &str) -> Option<String> {
        Connection::open(self.dir.path().join("data.sqlite3"))
            .unwrap()
            .query_row("SELECT value FROM auth_kv WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .ok()
    }
}

fn at(secs: i64) -> String {
    jiff::Timestamp::from_second(secs).unwrap().to_string()
}

fn social(access: &str, refresh: &str, expires: i64) -> Value {
    json!({
        "accessToken": access, "refreshToken": refresh, "expiresAt": at(expires),
        "authMethod": "social", "provider": "Google", "profileArn": ARN,
    })
}

fn idc(access: &str, refresh: &str, expires: i64) -> Value {
    json!({
        "accessToken": access, "refreshToken": refresh, "expiresAt": at(expires),
        "authMethod": "IdC", "provider": "BuilderId", "region": "us-east-1",
        "clientIdHash": HASH, "profileArn": ARN,
    })
}

fn cli_row(access: &str) -> String {
    json!({
        "access_token": access, "refresh_token": "aor-cli", "expires_at": at(NOW + 3600),
        "provider": "google", "profile_arn": ARN,
    })
    .to_string()
}

fn secret(v: &Value) -> Secret {
    Secret::new(v.to_string())
}

fn far() -> i64 {
    now() + 3600
}

#[test]
fn nothing_signed_in_reads_as_none() {
    let f = Fixture::new(true);
    assert_eq!(f.tool.read_live().unwrap(), None);
}

#[test]
fn the_live_sign_in_joins_the_ides_files_and_kiro_clis_rows() {
    let f = Fixture::new(true);
    f.put(TOKEN_FILE, &idc("aoa-1", "aor-1", far()));
    f.put(
        CONNECTION_FILE,
        &json!({"authMethod": "IdC", "provider": "BuilderId"}),
    );
    f.put(
        &format!("{HASH}.json"),
        &json!({"clientId": "c", "clientSecret": "s"}),
    );
    f.put("aws-cli-file.json", &json!({"untouched": true}));
    f.tool
        .cli
        .write(&json!({"kirocli:social:token": cli_row("aoa-cli")}).to_string())
        .unwrap();
    let live = SignIn::parse(&f.tool.read_live().unwrap().unwrap()).unwrap();
    let ide = live.ide.unwrap();
    assert_eq!(ide.token["accessToken"], "aoa-1");
    assert_eq!(ide.connection.unwrap()["provider"], "BuilderId");
    assert_eq!(ide.registration.unwrap()["clientId"], "c");
    assert!(live.cli.unwrap().contains_key("kirocli:social:token"));
}

#[test]
fn a_switch_writes_every_file_and_row_and_clears_what_the_account_lacks() {
    let f = Fixture::new(true);
    f.put(CONNECTION_FILE, &json!({"authMethod": "IdC"}));
    f.put("aws-cli-file.json", &json!({"untouched": true}));
    let bob = json!({"ide": {"token": social("aoa-b", "aor-b", far())},
                     "cli": {"kirocli:social:token": cli_row("aoa-bc")}});
    f.tool.write_live(&secret(&bob)).unwrap();
    assert_eq!(f.file(TOKEN_FILE).unwrap()["accessToken"], "aoa-b");
    assert!(
        f.file(CONNECTION_FILE).is_none(),
        "a social account has no connection"
    );
    assert_eq!(f.row("kirocli:social:token"), Some(cli_row("aoa-bc")));
    assert_eq!(
        f.row("kirocli:auth:last-forced-refresh-at").as_deref(),
        Some("1")
    );
    assert_eq!(
        f.tool.read_live().unwrap(),
        Some(SignIn::parse(&secret(&bob)).unwrap().to_secret())
    );

    let ide_only = json!({"ide": {"token": idc("aoa-c", "aor-c", far()),
                                  "registration": {"clientId": "c", "clientSecret": "s"}}});
    f.tool.write_live(&secret(&ide_only)).unwrap();
    assert_eq!(
        f.row("kirocli:social:token"),
        None,
        "kiro-cli signs out, not stays on bob"
    );
    assert_eq!(f.file(&format!("{HASH}.json")).unwrap()["clientId"], "c");

    f.tool.clear_live().unwrap();
    assert!(f.file(TOKEN_FILE).is_none());
    assert_eq!(f.file("aws-cli-file.json").unwrap()["untouched"], true);
    assert_eq!(f.tool.read_live().unwrap(), None);
}

#[cfg(unix)]
#[test]
fn the_written_token_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new(false);
    let s = json!({"ide": {"token": social("aoa-b", "aor-b", far())}});
    f.tool.write_live(&secret(&s)).unwrap();
    let mode = std::fs::metadata(f.cache(TOKEN_FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn without_kiro_cli_installed_its_part_waits_in_the_slot() {
    let f = Fixture::new(false);
    let s = json!({"ide": {"token": social("aoa-b", "aor-b", far())},
                   "cli": {"kirocli:social:token": cli_row("aoa-bc")}});
    f.tool.write_live(&secret(&s)).unwrap();
    assert!(!f.dir.path().join("data.sqlite3").exists(), "never created");
    assert_eq!(f.file(TOKEN_FILE).unwrap()["accessToken"], "aoa-b");
}

#[test]
fn a_damaged_token_file_is_an_error_and_is_left_alone() {
    let f = Fixture::new(false);
    std::fs::write(f.cache(TOKEN_FILE), "{not json").unwrap();
    assert!(f.tool.read_live().is_err());
    assert_eq!(
        std::fs::read_to_string(f.cache(TOKEN_FILE)).unwrap(),
        "{not json"
    );
}

#[test]
fn a_client_id_hash_that_is_not_hex_never_names_a_file() {
    let f = Fixture::new(false);
    let mut token = idc("aoa-c", "aor-c", far());
    token["clientIdHash"] = json!("../../evil");
    let s = json!({"ide": {"token": token, "registration": {"clientId": "c"}}});
    f.tool.write_live(&secret(&s)).unwrap();
    assert!(!f.dir.path().join("evil.json").exists());
    let entries: Vec<_> = std::fs::read_dir(f.dir.path().join("cache"))
        .unwrap()
        .collect();
    assert_eq!(
        entries.len(),
        2,
        "the token file and its previous copy only: {entries:?}"
    );
}

#[test]
fn identity_asks_kiro_once_per_token_and_never_shows_a_token() {
    let f = Fixture::new(false);
    f.api.user("aoa-1", "u-1");
    let s = secret(&json!({"ide": {"token": social("aoa-1", "aor-1", far())}}));
    let id = f.tool.identity(&s).unwrap();
    assert_eq!(id.key, "u-1");
    assert_eq!(id.email.as_deref(), Some("u-1@example.com"));
    assert_eq!(id.plan.as_deref(), Some("KIRO PRO"));
    f.tool.identity(&s).unwrap();
    assert_eq!(f.api.calls(), vec![format!("usage us-east-1 {ARN}")]);
    let unknown = secret(&json!({"ide": {"token": social("aoa-x", "aor-x", far())}}));
    let err = f.tool.identity(&unknown).unwrap_err().to_string();
    assert!(!err.contains("aoa-x"), "{err}");
}

#[test]
fn usage_is_the_months_credits() {
    let f = Fixture::new(false);
    f.api.user("aoa-1", "u-1");
    let s = secret(&json!({"ide": {"token": social("aoa-1", "aor-1", far())}}));
    let u = f.tool.usage(&s).unwrap().unwrap();
    assert_eq!(u.windows[0].kind, "month");
    assert!((u.windows[0].utilization - 25.0).abs() < 1e-9);
}

#[test]
fn a_social_refresh_rotates_the_refresh_token_and_keeps_every_other_field() {
    let f = Fixture::new(false);
    f.api
        .answer(Ok(json!({"accessToken": "aoa-2", "refreshToken": "aor-2",
                           "expiresIn": 3600})));
    let old = json!({"ide": {"token": social("aoa-1", "aor-1", NOW)},
                     "cli": {"kirocli:social:token": cli_row("aoa-cli")}});
    assert!(f.tool.needs_refresh(&secret(&old), NOW));
    assert!(f.tool.rotates(&secret(&old)));
    let fresh = SignIn::parse(&f.tool.refresh(&secret(&old), NOW).unwrap()).unwrap();
    let token = fresh.ide.unwrap().token;
    assert_eq!(token["accessToken"], "aoa-2");
    assert_eq!(token["refreshToken"], "aor-2");
    assert_eq!(token["provider"], "Google");
    assert_eq!(token["expiresAt"], at(NOW + 3600));
    assert!(fresh.cli.is_some(), "kiro-cli's side is kept as it was");
    assert_eq!(
        f.api.calls(),
        vec![format!(
            "refresh {} {{\"refreshToken\":\"aor-1\"}}",
            api::SOCIAL_REFRESH_URL
        )]
    );
}

#[test]
fn an_idc_refresh_goes_to_its_region_with_the_client_registration() {
    let f = Fixture::new(false);
    f.api
        .answer(Ok(json!({"accessToken": "aoa-2", "refreshToken": "aor-2",
                           "expiresIn": 900})));
    let old = json!({"ide": {"token": idc("aoa-1", "aor-1", NOW),
                             "registration": {"clientId": "cid", "clientSecret": "cs"}}});
    f.tool.refresh(&secret(&old), NOW).unwrap();
    let call = f.api.calls().remove(0);
    assert!(call.starts_with("refresh https://oidc.us-east-1.amazonaws.com/token "));
    assert!(call.contains("\"clientId\":\"cid\"") && call.contains("\"refreshToken\":\"aor-1\""));

    let no_reg = json!({"ide": {"token": idc("aoa-1", "aor-1", NOW)}});
    let err = f.tool.refresh(&secret(&no_reg), NOW).unwrap_err();
    assert!(matches!(err, RefreshError::Spent(_)), "{err}");
}

#[test]
fn a_cli_only_sign_in_is_left_for_kiro_cli_to_refresh() {
    let f = Fixture::new(false);
    let s = secret(&json!({"cli": {"kirocli:social:token": cli_row("aoa-cli")}}));
    assert!(!f.tool.needs_refresh(&s, NOW + 7200));
    assert!(matches!(
        f.tool.refresh(&s, NOW),
        Err(RefreshError::Transient(_))
    ));
    assert_eq!(f.tool.expires_at(&s), Some(NOW + 3600));
}

#[test]
fn a_closed_ides_expired_sign_in_is_refreshed_and_written_back() {
    let f = Fixture::new(false);
    f.put(TOKEN_FILE, &social("aoa-1", "aor-1", now() - 60));
    f.api
        .answer(Ok(json!({"accessToken": "aoa-2", "refreshToken": "aor-2",
                           "expiresIn": 3600})));
    // A plain read (every list, every app poll) never refreshes: only a capture does.
    f.tool.read_live().unwrap();
    assert!(f.api.calls().is_empty());
    assert_eq!(f.file(TOKEN_FILE).unwrap()["accessToken"], "aoa-1");

    f.tool.before_capture();
    let live = SignIn::parse(&f.tool.read_live().unwrap().unwrap()).unwrap();
    assert_eq!(live.ide.unwrap().token["refreshToken"], "aor-2");
    assert_eq!(f.file(TOKEN_FILE).unwrap()["accessToken"], "aoa-2");
    // Fresh now: no second refresh.
    f.tool.before_capture();
    assert_eq!(f.api.calls().len(), 1);
}

#[test]
fn an_open_ide_or_a_failed_refresh_leaves_the_live_file_alone() {
    let f = Fixture::new(false);
    let stale = social("aoa-1", "aor-1", now() - 60);
    f.put(TOKEN_FILE, &stale);
    f.apps.running.store(true, Ordering::SeqCst);
    f.api
        .answer(Ok(json!({"accessToken": "aoa-2", "expiresIn": 3600})));
    f.tool.before_capture();
    assert_eq!(
        f.file(TOKEN_FILE).unwrap(),
        stale,
        "Kiro refreshes its own while open"
    );
    assert!(f.api.calls().is_empty());

    f.apps.running.store(false, Ordering::SeqCst);
    f.api
        .answer(Err(RefreshError::Spent("invalid_grant".into())));
    f.tool.before_capture();
    assert!(f.tool.read_live().unwrap().is_some());
    assert_eq!(f.file(TOKEN_FILE).unwrap(), stale);
}

#[test]
fn a_switch_captures_the_live_account_and_needs_kiro_closed() {
    let f = Fixture::new(true);
    let (_sb, s) = store();
    f.api.user("aoa-a", "u-a");
    f.api.user("aoa-b", "u-b");
    let alice = secret(&json!({"ide": {"token": social("aoa-a", "aor-a", far())}}));
    let bob = secret(&json!({"ide": {"token": social("aoa-b", "aor-b", far())},
                             "cli": {"kirocli:social:token": cli_row("aoa-b")}}));
    let a = s
        .save(&alice, &f.tool.identity(&alice).unwrap(), None, None, 1)
        .unwrap()
        .0;
    let b = s
        .save(&bob, &f.tool.identity(&bob).unwrap(), None, None, 1)
        .unwrap()
        .0;
    // Alice is live and Kiro rotated her tokens since HaryX sealed them.
    f.api.user("aoa-a2", "u-a");
    f.put(TOKEN_FILE, &social("aoa-a2", "aor-a2", far()));
    s.set_active(Some(a.num)).unwrap();
    let swap = Swap {
        store: &s,
        tool: &f.tool,
        apps: f.apps.as_ref(),
    };
    let opts = SwitchOptions {
        reopen: false,
        now: NOW,
    };

    f.apps.running.store(true, Ordering::SeqCst);
    let err = switch::switch(swap, &b.num.to_string(), opts).unwrap_err();
    assert!(matches!(err, Error::AppRunning { .. }), "{err}");
    assert_eq!(f.file(TOKEN_FILE).unwrap()["accessToken"], "aoa-a2");

    let done = switch::switch(
        swap,
        &b.num.to_string(),
        SwitchOptions {
            reopen: true,
            ..opts
        },
    )
    .unwrap();
    assert_eq!(done.capture, Capture::Kept(a.num));
    assert!(done.reopened.is_some());
    assert!(
        s.sealed(&a).unwrap().expose().contains("aor-a2"),
        "the rotated token is kept"
    );
    assert_eq!(f.file(TOKEN_FILE).unwrap()["accessToken"], "aoa-b");
    assert_eq!(f.row("kirocli:social:token"), Some(cli_row("aoa-b")));
}

#[test]
fn a_parked_sign_in_is_refreshed_through_the_lease_and_sealed() {
    let f = Fixture::new(false);
    let (_sb, s) = store();
    f.api.user("aoa-1", "u-1");
    f.api.user("aoa-2", "u-1");
    let parked = secret(&json!({"ide": {"token": social("aoa-1", "aor-1", NOW + 10)}}));
    let account = s
        .save(&parked, &f.tool.identity(&parked).unwrap(), None, None, 1)
        .unwrap()
        .0;
    f.api
        .answer(Ok(json!({"accessToken": "aoa-2", "refreshToken": "aor-2",
                           "expiresIn": 3600})));
    let fresh = fresh_sign_in(&s, &f.tool, &account, NOW).unwrap();
    assert!(fresh.expose().contains("aor-2"));
    assert_eq!(s.sealed(&account).unwrap(), fresh);
}

#[test]
fn kiro_api_key_in_the_environment_is_a_warning() {
    let f = Fixture::new(false);
    assert!(f.tool.warnings().is_empty());
    let warned = KiroTool {
        warnings: vec!["KIRO_API_KEY is set".into()],
        ..KiroTool::at(
            &f.cache(""),
            &f.dir.path().join("x"),
            f.api.clone(),
            f.apps.clone(),
        )
    };
    assert_eq!(warned.warnings().len(), 1);
}

#[test]
fn kiro_clis_database_is_in_its_data_folder_on_each_os() {
    let mut env = crate::paths::PathEnv::with_home("/h");
    env.os = HostOs::MacOs;
    assert_eq!(
        cli_database(&env),
        PathBuf::from("/h/Library/Application Support/kiro-cli/data.sqlite3")
    );
    env.os = HostOs::Linux;
    env.xdg_data_home = None;
    assert_eq!(
        cli_database(&env),
        PathBuf::from("/h/.local/share/kiro-cli/data.sqlite3")
    );
    env.os = HostOs::Windows;
    env.local_app_data = Some("C:/Users/h/AppData/Local".into());
    assert_eq!(
        cli_database(&env),
        PathBuf::from("C:/Users/h/AppData/Local/kiro-cli/data.sqlite3")
    );
}

#[test]
fn a_registration_never_replaces_another_tools_file_or_carries_tokens() {
    let f = Fixture::new(false);
    // The AWS CLI's SSO token cache, named as a crafted account's clientIdHash says.
    let aws = json!({"startUrl": "https://corp.awsapps.com/start", "accessToken": "aws-at",
                     "clientId": "c", "clientSecret": "s"});
    f.put(&format!("{HASH}.json"), &aws);
    let s = json!({"ide": {"token": idc("aoa-c", "aor-c", far()),
                           "registration": {"clientId": "c2", "clientSecret": "s2"}}});
    let err = f.tool.write_live(&secret(&s)).unwrap_err().to_string();
    assert!(err.contains("not a Kiro client registration"), "{err}");
    assert_eq!(f.file(&format!("{HASH}.json")).unwrap(), aws);
    assert!(f.file(TOKEN_FILE).is_none(), "nothing switched");
    // Nor is such a file read into an account.
    f.put(TOKEN_FILE, &idc("aoa-c", "aor-c", far()));
    let live = SignIn::parse(&f.tool.read_live().unwrap().unwrap()).unwrap();
    assert!(live.ide.unwrap().registration.is_none());

    let carrying = json!({"ide": {"token": idc("aoa-c", "aor-c", far()),
        "registration": {"clientId": "c", "clientSecret": "s", "accessToken": "x"}}});
    assert!(
        SignIn::parse(&secret(&carrying))
            .unwrap()
            .ide
            .unwrap()
            .registration
            .is_none()
    );
}

#[test]
fn kiros_own_write_during_a_closed_ide_refresh_wins() {
    let f = Fixture::new(false);
    f.put(TOKEN_FILE, &social("aoa-1", "aor-1", now() - 60));
    let kiros = social("aoa-k", "aor-k", far()).to_string();
    *f.api.kiro_writes.lock().unwrap() = Some((f.cache(TOKEN_FILE), kiros.clone()));
    f.api.answer(Ok(
        json!({"accessToken": "aoa-2", "refreshToken": "aor-2", "expiresIn": 3600}),
    ));
    f.tool.before_capture();
    assert_eq!(std::fs::read_to_string(f.cache(TOKEN_FILE)).unwrap(), kiros);
}

#[test]
fn an_expiry_past_the_end_of_time_is_none_not_a_panic() {
    assert_eq!(expires_in(i64::MAX - 1, Some(10)), None);
    assert!(expires_in(NOW, Some(60)).is_some());
}

#[test]
fn a_switch_refreshes_a_closed_kiros_expired_sign_in_before_keeping_it() {
    let f = Fixture::new(false);
    let (_sb, s) = store();
    f.api.user("aoa-a", "u-a");
    f.api.user("aoa-a3", "u-a");
    f.api.user("aoa-b", "u-b");
    let alice = secret(&json!({"ide": {"token": social("aoa-a", "aor-a", far())}}));
    let bob = secret(&json!({"ide": {"token": social("aoa-b", "aor-b", far())}}));
    let a = s
        .save(&alice, &f.tool.identity(&alice).unwrap(), None, None, 1)
        .unwrap()
        .0;
    let b = s
        .save(&bob, &f.tool.identity(&bob).unwrap(), None, None, 1)
        .unwrap()
        .0;
    // Kiro rotated Alice's tokens, then was closed for longer than the access token lasts:
    // her live sign-in is one HaryX has never seen and Kiro's service no longer answers for.
    f.put(TOKEN_FILE, &social("aoa-a2", "aor-a2", now() - 60));
    s.set_active(Some(a.num)).unwrap();
    f.api.answer(Ok(
        json!({"accessToken": "aoa-a3", "refreshToken": "aor-a3", "expiresIn": 3600}),
    ));
    let swap = Swap {
        store: &s,
        tool: &f.tool,
        apps: f.apps.as_ref(),
    };
    let done = switch::switch(
        swap,
        &b.num.to_string(),
        SwitchOptions {
            reopen: false,
            now: NOW,
        },
    )
    .unwrap();
    assert_eq!(
        done.capture,
        Capture::Kept(a.num),
        "not a backup of an unknown sign-in"
    );
    assert!(
        s.sealed(&a).unwrap().expose().contains("aor-a3"),
        "Alice keeps her live refresh token"
    );
    assert_eq!(f.file(TOKEN_FILE).unwrap()["accessToken"], "aoa-b");
}

#[test]
fn debug_output_never_shows_a_token_or_a_client_secret() {
    let s = json!({"ide": {"token": idc("aoa-secret", "aor-secret", far()),
                           "registration": {"clientId": "cid", "clientSecret": "csecret"}},
                   "cli": {"kirocli:social:token": cli_row("aoa-cli-secret")}});
    let sign_in = SignIn::parse(&secret(&s)).unwrap();
    let shown = format!("{sign_in:?} {:?}", sign_in.bearer());
    for hidden in [
        "aoa-secret",
        "aor-secret",
        "csecret",
        "aoa-cli-secret",
        "aor-cli",
    ] {
        assert!(!shown.contains(hidden), "{shown}");
    }
    assert!(
        shown.contains("IdC") && shown.contains("kirocli:social:token"),
        "{shown}"
    );
}

#[test]
fn no_copy_of_a_client_secret_is_left_beside_its_registration() {
    let f = Fixture::new(false);
    let reg = json!({"clientId": "c", "clientSecret": "s"});
    f.put(&format!("{HASH}.json"), &reg);
    let s = json!({"ide": {"token": idc("aoa-c", "aor-c", far()), "registration": reg}});
    f.tool.write_live(&secret(&s)).unwrap();
    assert!(
        !f.cache(&format!(
            "{HASH}.json{}",
            crate::provider::swap::live::file::PREVIOUS_SUFFIX
        ))
        .exists()
    );
    assert_eq!(f.file(&format!("{HASH}.json")).unwrap(), reg);
}
