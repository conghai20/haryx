//! Two machines, one in-memory server: the engine end to end.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::profiles::MemoryObjects;
use super::remote::{Memory, Remote, Row};
use super::*;
use crate::settings::set_setting;
use crate::switcher::test_support::{TestSwitcher, sample};

const PASS: &str = "correct horse battery";
const USER: &str = "user-1";
const PROJECT: &str = "https://sso.example.test/realms/t";

pub(super) struct Machine {
    pub(super) sw: TestSwitcher,
    vault: Vault,
    _dir: tempfile::TempDir,
}

impl Machine {
    pub(super) fn new(roster: Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        Machine {
            sw: TestSwitcher::linux().with_roster(roster),
            vault: Vault::file(dir.path().join("account")),
            _dir: dir,
        }
    }

    pub(super) fn ctx<'a>(
        &'a self,
        remote: &'a dyn Remote,
        objects: &'a MemoryObjects,
    ) -> Context<'a> {
        Context {
            root: self.sw.backup_dir(),
            switcher: &self.sw,
            vault: &self.vault,
            remote,
            objects,
            user: USER,
            project: PROJECT,
            now: 1_800_000_000,
        }
    }

    fn account(&self, num: &str) -> Value {
        self.sw.roster()["accounts"][num].clone()
    }
}

pub(super) struct World {
    pub(super) server: Memory,
    pub(super) objects: MemoryObjects,
}

impl World {
    pub(super) fn new() -> Self {
        World {
            server: Memory::default(),
            objects: MemoryObjects::default(),
        }
    }

    pub(super) fn sync(&self, m: &Machine) -> Report {
        run(&m.ctx(&self.server, &self.objects)).unwrap()
    }

    pub(super) fn unlock(&self, m: &Machine) -> Unlocked {
        unlock(&m.ctx(&self.server, &self.objects), PASS).unwrap()
    }
}

#[test]
fn the_first_machine_sets_the_passphrase_and_the_next_must_know_it() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    assert!(w.unlock(&a).created);
    let wrong = unlock(&b.ctx(&w.server, &w.objects), "not the passphrase");
    assert_eq!(wrong.unwrap_err(), SyncError::WrongPassphrase);
    assert!(!w.unlock(&b).created);
    assert!(is_unlocked(&b.vault, USER, PROJECT));
    assert!(!is_unlocked(&b.vault, "someone-else", PROJECT));
}

#[test]
fn a_locked_machine_cannot_sync() {
    let w = World::new();
    let a = Machine::new(sample());
    let err = run(&a.ctx(&w.server, &w.objects)).unwrap_err();
    assert_eq!(err, SyncError::Locked);
    assert_eq!(err.code(), "locked");
}

#[test]
fn settings_travel_both_ways_and_local_only_ones_stay() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    set_setting(a.sw.backup_dir(), "autoswitch.threshold", "90").unwrap();
    set_setting(a.sw.backup_dir(), "history.import", "none").unwrap();
    assert_eq!(w.sync(&a).pushed, 4, "two accounts, settings and app prefs");
    let report = w.sync(&b);
    assert!(
        report.changed.contains(&"settings".to_owned()),
        "{report:?}"
    );
    let (b_settings, _) = sources::read_settings(b.sw.backup_dir()).unwrap();
    assert_eq!(b_settings.get("autoswitch.threshold"), Some(&json!(90.0)));
    assert!(!b_settings.contains_key("history.import"), "local only");

    crate::settings::unset_setting(b.sw.backup_dir(), "autoswitch.threshold").unwrap();
    w.sync(&b);
    w.sync(&a);
    let (a_settings, _) = sources::read_settings(a.sw.backup_dir()).unwrap();
    assert!(
        !a_settings.contains_key("autoswitch.threshold"),
        "an unset travels too"
    );
}

#[test]
fn account_settings_follow_and_accounts_elsewhere_are_listed() {
    let w = World::new();
    let only_on_a = json!({
        "activeAccountNumber": 1, "sequence": [1, 2, 3],
        "accounts": {
            "1": {"email": "account1@example.com", "uuid": "uuid-1", "alias": "work", "priority": 2},
            "2": {"email": "account2@example.com", "uuid": "uuid-2"},
            "3": {"email": "only-a@example.com", "uuid": "uuid-3", "alias": "spare",
                  "organizationName": "Acme"},
        },
    });
    let (a, b) = (Machine::new(only_on_a), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    w.sync(&a);
    let report = w.sync(&b);
    assert_eq!(b.account("1")["alias"], "work");
    assert_eq!(b.account("1")["priority"], 2);
    assert_eq!(
        report.other_machine_accounts,
        [state::RemoteAccount {
            email: "only-a@example.com".into(),
            organization_name: "Acme".into(),
            alias: "spare".into()
        }]
    );
    let status = status(b.sw.backup_dir(), &b.vault, Some((USER, PROJECT)));
    assert_eq!(status.other_machine_accounts.len(), 1);
    assert!(status.unlocked && status.last_sync_at.is_some());

    let forgotten = forget(&b.ctx(&w.server, &w.objects), "Only-A@example.com").unwrap();
    assert_eq!(forgotten, 1);
    assert!(
        status_of(&b).other_machine_accounts.is_empty(),
        "forgotten here at once"
    );
}

fn status_of(m: &Machine) -> Status {
    status(m.sw.backup_dir(), &m.vault, Some((USER, PROJECT)))
}

#[test]
fn the_server_sees_neither_emails_nor_values() {
    let w = World::new();
    let a = Machine::new(sample());
    w.unlock(&a);
    set_setting(a.sw.backup_dir(), "autoswitch.strategy", "best").unwrap();
    w.sync(&a);
    for row in w.server.snapshot() {
        for secret in ["account1@example.com", "best", "autoswitch"] {
            assert!(!row.body.contains(secret), "{} leaks {secret}", row.kind);
            assert!(!row.key.contains(secret));
        }
        assert!(row.key.is_empty() || row.key.len() == 64);
    }
}

#[test]
fn app_preferences_are_passed_along_untouched() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    let prefs: merge::Values = [
        ("theme".to_owned(), json!("dark")),
        ("macos.menuBarPercent".to_owned(), json!(true)),
        (
            "mascotStyles".to_owned(),
            json!({"account1@example.com": {"species": "otter"}}),
        ),
    ]
    .into_iter()
    .collect();
    sources::write_app_prefs(a.sw.backup_dir(), &merge::Values::new(), &prefs).unwrap();
    w.sync(&a);
    let report = w.sync(&b);
    assert!(report.changed.contains(&"app-prefs".to_owned()));
    assert_eq!(sources::read_app_prefs(b.sw.backup_dir()).unwrap().0, prefs);
}

#[test]
fn token_accounts_arrive_working_and_a_removal_here_is_respected() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    let key = "sk-ant-api03-test-key-value";
    let stored =
        a.sw.store_token_account(key, Some("ci@example.com"), None, true)
            .unwrap()
            .unwrap();
    assert!(!stored.updated);
    w.sync(&a);
    let report = w.sync(&b);
    assert!(
        report.changed.contains(&"credential".to_owned()),
        "{report:?}"
    );
    let roster = b.sw.roster();
    let (num, _) = roster["accounts"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, r)| r["email"] == "ci@example.com")
        .expect("the token account arrived");
    assert_eq!(
        b.sw.read_account_credentials(num, "ci@example.com", false),
        key
    );
    let logged = serde_json::to_string(&report.overwritten).unwrap();
    assert!(!logged.contains(key));
    for m in [&a, &b] {
        let state = std::fs::read_to_string(State::path(m.sw.backup_dir())).unwrap();
        assert!(
            !state.contains(key),
            "state.json keeps a digest, not the token"
        );
    }
    assert!(
        w.sync(&a).pushed == 0 && w.sync(&b).pushed == 0,
        "and stays settled"
    );

    // Removed on B on purpose: the next sync must not bring it back.
    b.sw.remove_account(num, true).unwrap();
    w.sync(&b);
    let back = b.sw.roster()["accounts"]
        .as_object()
        .unwrap()
        .values()
        .any(|r| r["email"] == "ci@example.com");
    assert!(!back, "a removed token account stays removed");
}

#[test]
fn the_token_set_last_wins_whatever_else_changed_since() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    let email = Some("ci@example.com");
    let (old, new) = ("sk-ant-oat01-old-token", "sk-ant-oat01-new-token");
    let tick = || std::thread::sleep(std::time::Duration::from_millis(1100));
    a.sw.store_token_account(old, email, None, true).unwrap();
    tick();
    b.sw.store_token_account(new, email, None, true).unwrap();
    tick();
    // Something unrelated rewrites A's account file after B set its token.
    let seq = a.sw.sequence_file().to_owned();
    std::fs::write(&seq, std::fs::read(&seq).unwrap()).unwrap();

    w.sync(&b);
    w.sync(&a);
    w.sync(&b);
    for m in [&a, &b] {
        let token = sources::read_accounts(&m.sw)
            .unwrap()
            .0
            .iter()
            .find(|acc| acc.email == "ci@example.com")
            .and_then(|acc| sources::token_of(&m.sw, acc));
        assert_eq!(token.as_deref(), Some(new), "the token set last wins");
    }
}

#[test]
fn browser_logins_never_reach_the_server() {
    let w = World::new();
    let a = Machine::new(sample());
    a.sw.write_account_credentials(
        "1",
        "account1@example.com",
        &crate::switcher::test_support::creds("at", 1),
    )
    .unwrap();
    w.unlock(&a);
    w.sync(&a);
    assert!(
        w.server
            .snapshot()
            .iter()
            .all(|r| r.kind != KIND_CREDENTIAL),
        "an OAuth login is not a credential row"
    );
}

#[test]
fn a_reset_elsewhere_locks_this_machine_until_it_unlocks_again() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    w.sync(&a);
    w.sync(&b);
    reset(&a.ctx(&w.server, &w.objects)).unwrap();
    assert!(!is_unlocked(&a.vault, USER, PROJECT));
    assert_eq!(
        run(&b.ctx(&w.server, &w.objects)).unwrap_err(),
        SyncError::KeyChanged
    );
    assert!(
        !is_unlocked(&b.vault, USER, PROJECT),
        "B forgot the old key"
    );

    // A sets a new passphrase and uploads again; B joins with it and nothing is lost.
    assert!(w.unlock(&a).created);
    w.sync(&a);
    assert!(!w.unlock(&b).created);
    w.sync(&b);
    assert_eq!(b.account("1")["email"], "account1@example.com");
}

#[test]
fn changing_the_passphrase_keeps_the_key() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    change_passphrase(&a.ctx(&w.server, &w.objects), "a brand new passphrase").unwrap();
    assert_eq!(
        unlock(&b.ctx(&w.server, &w.objects), PASS).unwrap_err(),
        SyncError::WrongPassphrase
    );
    unlock(&b.ctx(&w.server, &w.objects), "a brand new passphrase").unwrap();
    w.sync(&a);
    w.sync(&b);
}

/// A server where another machine writes first, once.
pub(super) struct Contended<'a> {
    pub(super) inner: &'a Memory,
    pub(super) raced: AtomicBool,
}

impl Remote for Contended<'_> {
    fn list(&self) -> Result<Vec<Row>, SyncError> {
        self.inner.list()
    }
    fn insert(&self, kind: &str, key: &str, body: &str) -> Result<Option<Row>, SyncError> {
        self.inner.insert(kind, key, body)
    }
    fn update(&self, kind: &str, key: &str, body: &str, v: i64) -> Result<Option<Row>, SyncError> {
        if !self.raced.swap(true, Ordering::SeqCst) {
            let current = self.inner.list()?;
            let row = current
                .iter()
                .find(|r| r.kind == kind && r.key == key)
                .unwrap();
            self.inner.update(kind, key, &row.body, row.version)?;
        }
        self.inner.update(kind, key, body, v)
    }
    fn delete(&self, kind: &str, key: &str) -> Result<(), SyncError> {
        self.inner.delete(kind, key)
    }
    fn delete_all(&self) -> Result<(), SyncError> {
        self.inner.delete_all()
    }
}

#[test]
fn a_write_that_loses_a_race_starts_over_and_succeeds() {
    let w = World::new();
    let a = Machine::new(sample());
    w.unlock(&a);
    w.sync(&a);
    set_setting(a.sw.backup_dir(), "autoswitch.threshold", "80").unwrap();
    let contended = Contended {
        inner: &w.server,
        raced: AtomicBool::new(false),
    };
    run(&a.ctx(&contended, &w.objects)).unwrap();
    assert!(contended.raced.load(Ordering::SeqCst));
}

/// `profiles::push` of `bytes`, through a temporary file as the command uses.
fn push_bytes(ctx: &Context<'_>, name: &str, bytes: &[u8]) -> Result<profiles::Entry, SyncError> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p.haryx-profile");
    std::fs::write(&file, bytes).unwrap();
    profiles::push(ctx, name, &file)
}

/// `profiles::pull` into a temporary file, read back.
fn pull_bytes(ctx: &Context<'_>, name: &str) -> Result<Option<Vec<u8>>, SyncError> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p.haryx-profile");
    Ok(profiles::pull(ctx, name, &file)?.then(|| std::fs::read(&file).unwrap()))
}

#[test]
fn profiles_round_trip_encrypted_and_are_capped() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    let ctx_a = a.ctx(&w.server, &w.objects);
    push_bytes(&ctx_a, "work", b"profile bytes").unwrap();
    let stored = w.objects.files.lock().unwrap().clone();
    let (name, bytes) = stored.iter().next().unwrap();
    assert!(name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(!String::from_utf8_lossy(bytes).contains("profile bytes"));

    let ctx_b = b.ctx(&w.server, &w.objects);
    assert_eq!(profiles::list(&ctx_b).unwrap()[0].name, "work");
    assert_eq!(
        pull_bytes(&ctx_b, "work").unwrap().as_deref(),
        Some(&b"profile bytes"[..])
    );
    assert_eq!(pull_bytes(&ctx_b, "nope").unwrap(), None);
    push_bytes(&ctx_a, "two", b"2").unwrap();
    push_bytes(&ctx_a, "three", b"3").unwrap();
    push_bytes(&ctx_a, "work", b"replaced").unwrap();
    assert!(matches!(
        push_bytes(&ctx_a, "four", b"4"),
        Err(SyncError::Invalid(_))
    ));
    assert!(profiles::remove(&ctx_b, "two").unwrap());
    assert!(!profiles::remove(&ctx_b, "two").unwrap());
    assert_eq!(profiles::list(&ctx_a).unwrap().len(), 2);

    // The server hands back one profile's file under another's name: refused, not imported.
    {
        let mut files = w.objects.files.lock().unwrap();
        let names: Vec<String> = files.keys().cloned().collect();
        let first = files[&names[0]].clone();
        files.insert(names[1].clone(), first);
    }
    let pulled: Vec<_> = ["work", "three"]
        .iter()
        .map(|n| pull_bytes(&ctx_b, n))
        .collect();
    assert!(pulled.iter().any(Result::is_err), "{pulled:?}");

    reset(&ctx_a).unwrap();
    assert!(
        w.objects.files.lock().unwrap().is_empty(),
        "reset removes the files too"
    );
}

#[test]
fn a_value_one_machine_cannot_take_is_not_removed_everywhere() {
    let w = World::new();
    let on_a = json!({
        "activeAccountNumber": 1, "sequence": [1, 2],
        "accounts": {
            "1": {"email": "account1@example.com", "uuid": "uuid-1", "alias": "home"},
            "2": {"email": "account2@example.com", "uuid": "uuid-2"},
        },
    });
    let on_b = json!({
        "activeAccountNumber": 1, "sequence": [1, 2],
        "accounts": {
            "1": {"email": "account1@example.com", "uuid": "uuid-1"},
            "2": {"email": "account2@example.com", "uuid": "uuid-2", "alias": "home"},
        },
    });
    let (a, b) = (Machine::new(on_a), Machine::new(on_b));
    w.unlock(&a);
    w.unlock(&b);
    w.sync(&a);
    let report = w.sync(&b);
    assert!(
        report.skipped.iter().any(|s| s.contains("alias")),
        "{report:?}"
    );
    assert!(
        b.account("1").get("alias").is_none(),
        "taken here by account 2"
    );
    w.sync(&b);
    w.sync(&a);
    assert_eq!(a.account("1")["alias"], "home", "A keeps it");
}

#[test]
fn a_synced_token_never_replaces_a_working_browser_login() {
    let w = World::new();
    let only_2 = json!({
        "activeAccountNumber": 2, "sequence": [2],
        "accounts": {"2": {"email": "account2@example.com", "uuid": "uuid-2"}},
    });
    let (a, b) = (Machine::new(only_2), Machine::new(sample()));
    let login = crate::switcher::test_support::creds("browser-at", 1);
    b.sw.write_account_credentials("1", "account1@example.com", &login)
        .unwrap();
    let before =
        b.sw.read_account_credentials("1", "account1@example.com", false);
    a.sw.store_token_account(
        "sk-ant-api03-for-account-1",
        Some("account1@example.com"),
        None,
        true,
    )
    .unwrap();
    w.unlock(&a);
    w.unlock(&b);
    w.sync(&a);
    let report = w.sync(&b);
    assert!(
        report.skipped.iter().any(|s| s.contains("own sign-in")),
        "{report:?}"
    );
    assert_eq!(
        b.sw.read_account_credentials("1", "account1@example.com", false),
        before
    );
}

const TOKEN: &str = "sk-ant-oat01-for-account-1";

/// Machine `a` holds account 1 as `token`; machine `b` as a browser login with an org.
fn token_here_login_there(w: &World, token: &str) -> (Machine, Machine) {
    let a = Machine::new(json!({
        "activeAccountNumber": 2, "sequence": [2],
        "accounts": {"2": {"email": "account2@example.com", "uuid": "uuid-2"}},
    }));
    let b = Machine::new(json!({
        "activeAccountNumber": 2, "sequence": [1, 2],
        "accounts": {
            "1": {"email": "account1@example.com", "uuid": "uuid-1",
                  "organizationUuid": "org-1", "organizationName": "Acme", "alias": "work"},
            "2": {"email": "account2@example.com", "uuid": "uuid-2"},
        },
    }));
    a.sw.store_token_account(token, Some("account1@example.com"), None, true)
        .unwrap();
    let login = crate::switcher::test_support::creds("browser-at", 1);
    b.sw.write_account_credentials("1", "account1@example.com", &login)
        .unwrap();
    w.unlock(&a);
    w.unlock(&b);
    (a, b)
}

/// What a refresh refused with `invalid_grant` leaves behind for account 1.
fn kill_login(m: &Machine) {
    kill_login_in(m, "org-1");
}

fn kill_login_in(m: &Machine, org: &str) {
    let creds =
        m.sw.read_account_credentials("1", "account1@example.com", false);
    let record = crate::usage_store::FetchRecord::failure("invalid_grant", None)
        .with_struck_fp(crate::oauth::credential_fingerprint(&creds));
    let identity = ("account1@example.com".to_owned(), org.to_owned());
    m.sw.usage_store
        .record(
            &[("1".to_owned(), record)].into(),
            &[("1".to_owned(), identity)].into(),
            None,
            None,
        )
        .unwrap();
    assert!(m.sw.slot_token_dead("1", "account1@example.com"));
}

fn token_on(m: &Machine) -> Option<String> {
    let (accounts, _) = sources::read_accounts(&m.sw).unwrap();
    let account = accounts
        .iter()
        .find(|a| a.email == "account1@example.com")?;
    sources::token_of(&m.sw, account)
}

#[test]
fn a_synced_setup_token_replaces_a_dead_browser_login_in_place() {
    let w = World::new();
    let (a, b) = token_here_login_there(&w, TOKEN);
    w.sync(&a);
    kill_login(&b);
    let report = w.sync(&b);
    assert!(report.skipped.is_empty(), "{report:?}");
    assert_eq!(token_on(&b).as_deref(), Some(TOKEN));
    assert_eq!(b.account("1")["alias"], "work", "settings kept");
    assert_eq!(b.sw.roster()["accounts"].as_object().unwrap().len(), 2);
    assert!(!b.sw.slot_token_dead("1", "account1@example.com"));
    w.sync(&b);
    w.sync(&a);
    assert_eq!(token_on(&a).as_deref(), Some(TOKEN), "still there on a");
}

#[test]
fn a_dead_login_that_replaced_a_synced_token_takes_the_token_back() {
    let w = World::new();
    let (a, b) = token_here_login_there(&w, TOKEN);
    w.sync(&a);
    let login =
        b.sw.read_account_credentials("1", "account1@example.com", false);
    kill_login(&b);
    w.sync(&b);
    // Signed in again through the browser: that login wins while it works.
    b.sw.write_account_credentials("1", "account1@example.com", &login)
        .unwrap();
    let mut roster = Value::Object(b.sw.roster());
    roster["accounts"]["1"]["organizationUuid"] = json!("org-1");
    b.sw.write_json(b.sw.sequence_file(), roster.as_object().unwrap())
        .unwrap();
    w.sync(&b);
    assert_eq!(token_on(&b), None);
    kill_login(&b);
    w.sync(&b);
    assert_eq!(token_on(&b).as_deref(), Some(TOKEN));
}

#[test]
fn a_dead_live_login_is_replaced_in_claude_code_too() {
    let w = World::new();
    let (a, b) = token_here_login_there(&w, TOKEN);
    w.sync(&a);
    b.sw.set_live("account1@example.com", "org-1");
    let login =
        b.sw.read_account_credentials("1", "account1@example.com", false);
    b.sw.write_credentials(&login).unwrap();
    kill_login(&b);
    let report = w.sync(&b);
    assert!(report.skipped.is_empty(), "{report:?}");
    let live = b.sw.store.read_active_credentials().value.unwrap();
    assert!(live.contains(TOKEN), "the token is live");
    assert_eq!(b.sw.current_account_number().unwrap(), Some("1".into()));
}

/// Signed in again inside Claude Code: only the backup is still the dead login.
#[test]
fn a_fresh_live_login_over_a_dead_backup_is_kept() {
    let w = World::new();
    let (a, b) = token_here_login_there(&w, TOKEN);
    w.sync(&a);
    kill_login(&b);
    b.sw.set_live("account1@example.com", "org-1");
    let fresh = crate::switcher::test_support::creds("fresh-at", 9_999_999_999_000);
    b.sw.write_credentials(&fresh).unwrap();
    let report = w.sync(&b);
    assert!(
        report.skipped.iter().any(|s| s.contains("own sign-in")),
        "{report:?}"
    );
    let live = b.sw.store.read_active_credentials().value.unwrap();
    assert!(live.contains("fresh-at"));
    assert_eq!(token_on(&b), None);
}

/// Without an org the token is stored in the same slot, which the live identity still matches: the
/// switch must not save the dead login over it.
#[test]
fn a_dead_live_login_without_an_org_does_not_come_back() {
    let w = World::new();
    let (a, b) = token_here_login_there(&w, TOKEN);
    w.sync(&a);
    let mut roster = b.sw.roster();
    roster["accounts"]["1"]["organizationUuid"] = json!("");
    b.sw.write_json(b.sw.sequence_file(), &roster).unwrap();
    b.sw.set_live("account1@example.com", "");
    let login =
        b.sw.read_account_credentials("1", "account1@example.com", false);
    b.sw.write_credentials(&login).unwrap();
    kill_login_in(&b, "");
    w.sync(&b);
    assert_eq!(token_on(&b).as_deref(), Some(TOKEN));
    let live = b.sw.store.read_active_credentials().value.unwrap();
    assert!(live.contains(TOKEN), "the token is live");
}

#[test]
fn a_dead_login_whose_session_profile_holds_conversations_is_left_alone() {
    let w = World::new();
    let (a, b) = token_here_login_there(&w, TOKEN);
    w.sync(&a);
    kill_login(&b);
    let profile = b.sw.session_dir("1", "account1@example.com");
    let projects = profile.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    w.sync(&b);
    assert_eq!(token_on(&b), None);
    assert!(projects.exists());
}

#[test]
fn an_api_key_never_replaces_a_dead_browser_login() {
    let w = World::new();
    let (a, b) = token_here_login_there(&w, "sk-ant-api03-for-account-1");
    w.sync(&a);
    kill_login(&b);
    let report = w.sync(&b);
    assert!(
        report.skipped.iter().any(|s| s.contains("own sign-in")),
        "{report:?}"
    );
    assert_eq!(token_on(&b), None);
}

/// A setup token carries no org, so the same account signed in through the browser elsewhere
/// (with its org) is matched by email alone: never imported beside that login, never listed as
/// an account only the other machine has.
#[test]
fn a_token_matches_a_browser_login_by_email_whatever_its_org() {
    let w = World::new();
    let token_only = json!({
        "activeAccountNumber": 2, "sequence": [2],
        "accounts": {"2": {"email": "account2@example.com", "uuid": "uuid-2"}},
    });
    let with_org = json!({
        "activeAccountNumber": 1, "sequence": [1, 2],
        "accounts": {
            "1": {"email": "account1@example.com", "uuid": "uuid-1",
                  "organizationUuid": "org-cube", "organizationName": "Cube"},
            "2": {"email": "account2@example.com", "uuid": "uuid-2"},
        },
    });
    let (a, b) = (Machine::new(token_only), Machine::new(with_org));
    a.sw.store_token_account(
        "sk-ant-oat01-for-account-1",
        Some("Account1@example.com"),
        None,
        true,
    )
    .unwrap();
    w.unlock(&a);
    w.unlock(&b);
    w.sync(&a);
    let report = w.sync(&b);
    assert!(
        report.skipped.iter().any(|s| s.contains("own sign-in")),
        "{report:?}"
    );
    let emails = |m: &Machine| -> Vec<String> {
        let accounts = m.sw.roster()["accounts"].as_object().unwrap().clone();
        accounts
            .values()
            .map(|a| a["email"].as_str().unwrap().to_lowercase())
            .collect()
    };
    assert_eq!(
        emails(&b)
            .iter()
            .filter(|e| *e == "account1@example.com")
            .count(),
        1,
        "no second account1 beside the login"
    );
    assert!(report.other_machine_accounts.is_empty(), "{report:?}");
    assert!(w.sync(&a).other_machine_accounts.is_empty());
}

#[test]
fn a_row_that_does_not_open_is_replaced_not_a_lockout() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    w.sync(&a);
    let settings = w
        .server
        .snapshot()
        .into_iter()
        .find(|r| r.kind == KIND_SETTINGS)
        .unwrap();
    w.server
        .update(KIND_SETTINGS, "", "garbage", settings.version)
        .unwrap()
        .unwrap();
    w.sync(&b);
    assert!(is_unlocked(&b.vault, USER, PROJECT), "B keeps its key");
    let row = w
        .server
        .snapshot()
        .into_iter()
        .find(|r| r.kind == KIND_SETTINGS)
        .unwrap();
    assert_ne!(row.body, "garbage", "replaced with B's copy");
    w.sync(&a);
}

#[test]
fn a_replayed_old_row_is_not_taken() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    set_setting(a.sw.backup_dir(), "autoswitch.threshold", "80").unwrap();
    w.sync(&a);
    let old = w
        .server
        .snapshot()
        .into_iter()
        .find(|r| r.kind == KIND_SETTINGS)
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    set_setting(a.sw.backup_dir(), "autoswitch.threshold", "90").unwrap();
    w.sync(&a);
    w.sync(&b);
    let now = w
        .server
        .snapshot()
        .into_iter()
        .find(|r| r.kind == KIND_SETTINGS)
        .unwrap();
    // The server puts the old body back under a raised version.
    w.server
        .update(KIND_SETTINGS, "", &old.body, now.version)
        .unwrap()
        .unwrap();
    w.sync(&b);
    let (b_settings, _) = sources::read_settings(b.sw.backup_dir()).unwrap();
    assert_eq!(b_settings.get("autoswitch.threshold"), Some(&json!(90.0)));
}

// --- usage (plan task 12) -----------------------------------------------------------------------

/// One stored usage-history row at `hour`, with a project path and session id that must not sync.
fn write_usage(m: &Machine, hour: i64, account: i64, model: &str, output: u64) {
    let dir = m.sw.backup_dir().join("usage").join("days");
    std::fs::create_dir_all(&dir).unwrap();
    let day = jiff::Timestamp::from_second(hour)
        .unwrap()
        .strftime("%Y-%m-%d")
        .to_string();
    let row = json!({"hour": hour, "account": account, "project": "/Users/me/secret-project",
        "session": "sess-abc-123", "model": model, "replies": 2, "input": 10, "output": output,
        "cacheRead": 30, "cacheWrite5m": 4, "cacheWrite1h": 0});
    let path = dir.join(format!("{day}.jsonl"));
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&format!("{row}\n"));
    std::fs::write(path, text).unwrap();
}

fn usage_month(at: i64) -> String {
    jiff::Timestamp::from_second(at)
        .unwrap()
        .to_zoned(jiff::tz::TimeZone::system())
        .strftime("%Y-%m")
        .to_string()
}

fn sync_key(m: &Machine) -> SyncKey {
    load_key(&m.vault, USER, PROJECT).unwrap().unwrap()
}

#[test]
fn each_machine_writes_only_its_own_usage_rows_and_reads_every_machines() {
    let w = World::new();
    let (a, b) = (Machine::new(sample()), Machine::new(sample()));
    w.unlock(&a);
    w.unlock(&b);
    let now = 1_800_000_000; // mid-January 2027
    write_usage(&a, now - 3 * 3_600, 1, "claude-opus-4-5", 500);
    write_usage(&a, now - 3 * 3_600, 1, "claude-opus-4-5", 100);
    write_usage(&b, now - 35 * 86_400, 2, "claude-sonnet-5", 70);
    std::fs::write(
        b.sw.backup_dir().join("usage").join("quota.jsonl"),
        format!(
            "{}\n",
            json!({"at": now - 35 * 86_400, "account": 2, "fiveHour": 40.0, "sevenDay": null})
        ),
    )
    .unwrap();

    w.sync(&a);
    w.sync(&b);
    let rows = w.server.snapshot();
    let (ida, idb) = (
        crate::machine::machine_id(a.sw.backup_dir()),
        crate::machine::machine_id(b.sw.backup_dir()),
    );
    assert_ne!(ida, idb);
    for m in [&a, &b] {
        let all = usage::read_all(&sync_key(m), &rows);
        assert_eq!(all.len(), 2, "each machine reads both: {all:?}");
        let mine = all.iter().find(|u| u.machine_id == ida).unwrap();
        assert_eq!(mine.month, usage_month(now - 3 * 3_600));
        assert_eq!(mine.days.len(), 1, "same day, account and model add up");
        assert_eq!(mine.days[0].output, 600);
        assert_eq!(mine.days[0].replies, 4);
        assert_eq!(
            mine.days[0].account.as_deref(),
            Some("account1@example.com")
        );
        let theirs = all.iter().find(|u| u.machine_id == idb).unwrap();
        assert_eq!(theirs.month, usage_month(now - 35 * 86_400));
        assert_eq!(
            theirs.days[0].account.as_deref(),
            Some("account2@example.com")
        );
        assert_eq!(theirs.quota[0].five_hour_pct, Some(40.0));
    }

    // No project path, session id or file name in the plaintext.
    let key = sync_key(&a);
    for row in rows.iter().filter(|r| r.kind == KIND_USAGE) {
        let Opened::Doc(doc) = open(&key, row) else {
            panic!("a usage row did not open");
        };
        let plain = serde_json::to_string(&doc).unwrap();
        for leak in ["secret-project", "sess-abc", ".jsonl", "/Users/"] {
            assert!(!plain.contains(leak), "{leak} in {plain}");
        }
    }

    // Nothing changed: nothing written, and B never touched A's row.
    let versions = |rows: &[Row]| -> Vec<(String, i64)> {
        rows.iter()
            .filter(|r| r.kind == KIND_USAGE)
            .map(|r| (r.key.clone(), r.version))
            .collect()
    };
    let before = versions(&rows);
    assert_eq!(w.sync(&a).pushed, 0);
    assert_eq!(w.sync(&b).pushed, 0);
    assert_eq!(versions(&w.server.snapshot()), before);

    // New usage on A replaces only A's row.
    write_usage(&a, now - 3_600, 1, "claude-opus-4-5", 1);
    assert_eq!(w.sync(&a).pushed, 1);
    let after = versions(&w.server.snapshot());
    let changed: Vec<_> = after.iter().filter(|r| !before.contains(r)).collect();
    assert_eq!(changed.len(), 1);
    assert_eq!(
        changed[0].0,
        key.row_key(&usage::label(&ida, &usage_month(now)))
    );
}

#[test]
fn usage_rows_older_than_a_year_are_dropped_and_a_moved_row_is_not_read() {
    let w = World::new();
    let a = Machine::new(sample());
    w.unlock(&a);
    let key = sync_key(&a);
    let id = crate::machine::machine_id(a.sw.backup_dir());
    let old = crate::contracts::UsageSync {
        schema: usage::SCHEMA,
        machine_id: id.clone(),
        month: "2025-06".into(),
        updated_at: "2025-06-30T00:00:00Z".into(),
        days: vec![],
        quota: vec![],
    };
    let values: merge::Values = match serde_json::to_value(&old).unwrap() {
        Value::Object(map) => map.into_iter().collect(),
        _ => unreachable!(),
    };
    let ctx = a.ctx(&w.server, &w.objects);
    let old_key = key.row_key(&usage::label(&id, "2025-06"));
    write_row(&ctx, &key, KIND_USAGE, &old_key, values.clone(), 0, None).unwrap();
    // The same body under another month's key: tampering, never read as that machine's.
    let moved = key.row_key(&usage::label(&id, "2026-12"));
    write_row(&ctx, &key, KIND_USAGE, &moved, values, 0, None).unwrap();
    assert_eq!(usage::read_all(&key, &w.server.snapshot()).len(), 1);

    w.sync(&a);
    let left = w.server.snapshot();
    assert!(
        !left.iter().any(|r| r.key == old_key),
        "a row past 13 months goes"
    );
    assert!(usage::read_all(&key, &left).is_empty());
}

#[test]
fn a_setting_saved_while_the_sync_runs_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    crate::settings::set_setting(root, "autoswitch.threshold", "90").unwrap();
    let (read, _) = sources::read_settings(root).unwrap();
    // While the sync talks to the server, `brain notion connect` saves the runner here.
    crate::settings::set_setting(root, "brain.notionMachine", "mac").unwrap();
    let mut wanted = read.clone();
    wanted.insert("autoswitch.threshold".into(), json!(80.0));
    sources::write_settings(root, &read, &wanted).unwrap();
    let (now, _) = sources::read_settings(root).unwrap();
    assert_eq!(now.get("brain.notionMachine"), Some(&json!("mac")));
    assert_eq!(now.get("autoswitch.threshold"), Some(&json!(80.0)));

    // App preferences likewise.
    let prefs = |pairs: &[(&str, serde_json::Value)]| -> merge::Values {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    };
    sources::write_app_prefs(
        root,
        &merge::Values::new(),
        &prefs(&[("theme", json!("dark"))]),
    )
    .unwrap();
    let (read, _) = sources::read_app_prefs(root).unwrap();
    sources::write_app_prefs(
        root,
        &read,
        &prefs(&[("theme", json!("dark")), ("mascot", json!(true))]),
    )
    .unwrap();
    let wanted = prefs(&[("theme", json!("light"))]);
    sources::write_app_prefs(root, &prefs(&[("theme", json!("dark"))]), &wanted).unwrap();
    let (now, _) = sources::read_app_prefs(root).unwrap();
    assert_eq!(
        now,
        prefs(&[("theme", json!("light")), ("mascot", json!(true))])
    );
}
