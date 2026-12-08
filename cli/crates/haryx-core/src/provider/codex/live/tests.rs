//! Each live backend against a temp `CODEX_HOME` and an in-memory keyring.

use super::*;
use crate::credentials::test_support::FakeKeychain;
use crate::provider::codex::store::tests::auth;

struct Fixture {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    system: PathBuf,
    keyring: Arc<FakeKeychain>,
}

fn fixture() -> Fixture {
    let tmp = tempfile::TempDir::new().unwrap();
    let home = crate::fsutil::canonicalize(tmp.path())
        .unwrap()
        .join("codex");
    let system = tmp.path().join("etc");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&system).unwrap();
    Fixture {
        _tmp: tmp,
        home,
        system,
        keyring: Arc::new(FakeKeychain::default()),
    }
}

impl Fixture {
    fn config(&self, text: &str) {
        std::fs::write(self.home.join("config.toml"), text).unwrap();
    }

    fn resolve(&self) -> LiveConfig {
        LiveConfig::resolve(&self.home, Some(&self.system)).unwrap()
    }

    fn live(&self, mode: StoreMode, layout: Layout) -> Live {
        Live::new(
            self.home.clone(),
            LiveConfig { mode, layout },
            self.keyring.clone(),
        )
        .with_work_factor(2)
    }
}

#[test]
fn resolves_the_store_as_codex_does() {
    let f = fixture();
    let default_layout = if cfg!(windows) {
        Layout::Secrets
    } else {
        Layout::Direct
    };
    assert_eq!(
        f.resolve(),
        LiveConfig {
            mode: StoreMode::File,
            layout: default_layout
        }
    );
    f.config("cli_auth_credentials_store = \"keyring\"\n[features]\nsecret_auth_storage = true\n");
    assert_eq!(
        f.resolve(),
        LiveConfig {
            mode: StoreMode::Keyring,
            layout: Layout::Secrets
        }
    );
    std::fs::write(
        f.system.join("requirements.toml"),
        "cli_auth_credentials_store = \"file\"\n",
    )
    .unwrap();
    assert_eq!(f.resolve().mode, StoreMode::File, "requirements win");
    std::fs::remove_file(f.system.join("requirements.toml")).unwrap();
    f.config("cli_auth_credentials_store = \"vault\"\n");
    assert!(LiveConfig::resolve(&f.home, Some(&f.system)).is_err());
    f.config("[features]\nsecret_auth_storage = false\n");
    std::fs::write(
        f.system.join("config.toml"),
        "cli_auth_credentials_store = \"auto\"\n",
    )
    .unwrap();
    assert_eq!(
        f.resolve(),
        LiveConfig {
            mode: StoreMode::Auto,
            layout: Layout::Direct
        }
    );
}

#[test]
fn file_store_writes_auth_json_privately_and_reads_it_back() {
    let f = fixture();
    let live = f.live(StoreMode::File, Layout::Direct);
    assert_eq!(live.read().unwrap(), None);
    let a = auth("a@x.com", "1");
    live.write(&a).unwrap();
    let text = std::fs::read_to_string(f.home.join(AUTH_FILE)).unwrap();
    assert!(
        text.contains("\n  \"tokens\""),
        "pretty-printed as Codex writes it"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(f.home.join(AUTH_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert_eq!(live.read().unwrap(), Some(a));
    assert!(
        f.keyring.all_calls().is_empty(),
        "file store never asks the keyring"
    );
}

#[test]
fn direct_keyring_holds_the_compact_json_and_deletes_the_file() {
    let f = fixture();
    std::fs::write(f.home.join(AUTH_FILE), auth("old@x.com", "0").to_pretty()).unwrap();
    let live = f.live(StoreMode::Keyring, Layout::Direct);
    let a = auth("a@x.com", "1");
    live.write(&a).unwrap();
    assert!(!f.home.join(AUTH_FILE).exists());
    let account = format!("cli|{}", home_hash(&f.home));
    let stored = f.keyring.get(DIRECT_SERVICE, &account).unwrap();
    assert_eq!(stored, a.to_compact());
    assert_eq!(live.read().unwrap(), Some(a));
}

#[test]
fn keyring_entry_wins_over_the_file() {
    let f = fixture();
    let account = format!("cli|{}", home_hash(&f.home));
    f.keyring
        .put_for(DIRECT_SERVICE, &account, &auth("k@x.com", "1").to_compact());
    std::fs::write(f.home.join(AUTH_FILE), auth("f@x.com", "1").to_pretty()).unwrap();
    let live = f.live(StoreMode::Auto, Layout::Direct);
    let read = live.read().unwrap().unwrap();
    assert_eq!(read.identity().unwrap().email.as_deref(), Some("k@x.com"));
}

#[test]
fn auto_falls_back_to_the_file_when_the_keyring_fails() {
    let f = fixture();
    f.keyring.fail_all();
    let live = f.live(StoreMode::Auto, Layout::Direct);
    let a = auth("a@x.com", "1");
    live.write(&a).unwrap();
    assert!(f.home.join(AUTH_FILE).exists());
    assert_eq!(live.read().unwrap(), Some(a));
    let keyring_only = f.live(StoreMode::Keyring, Layout::Direct);
    assert!(keyring_only.write(&auth("b@x.com", "1")).is_err());
}

#[test]
fn secrets_file_round_trips_and_keeps_other_secrets() {
    let f = fixture();
    let account = format!("secrets|{}", home_hash(&f.home));
    f.keyring
        .put_for(SECRETS_SERVICE, &account, "existing-pass");
    let other = json!({"version": 1, "secrets": {"global/OTHER": "x", SECRET_KEY: "{}"}});
    let cipher = encrypt(other.to_string().as_bytes(), "existing-pass", Some(2)).unwrap();
    std::fs::create_dir_all(f.home.join("secrets")).unwrap();
    std::fs::write(f.home.join("secrets").join(SECRETS_FILE), cipher).unwrap();

    let live = f.live(StoreMode::Keyring, Layout::Secrets);
    let a = auth("a@x.com", "1");
    live.write(&a).unwrap();
    assert_eq!(live.read().unwrap(), Some(a.clone()));
    let plain = decrypt(
        &std::fs::read(f.home.join("secrets").join(SECRETS_FILE)).unwrap(),
        "existing-pass",
    )
    .unwrap();
    let file: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(file["secrets"]["global/OTHER"], "x");
    assert_eq!(file["secrets"][SECRET_KEY], a.to_compact());
    assert_eq!(
        f.keyring.get(SECRETS_SERVICE, &account).as_deref(),
        Some("existing-pass"),
        "the passphrase is reused"
    );
}

#[test]
fn secrets_passphrase_is_made_when_missing() {
    let f = fixture();
    let live = f.live(StoreMode::Keyring, Layout::Secrets);
    assert_eq!(live.read().unwrap(), None);
    let a = auth("a@x.com", "1");
    live.write(&a).unwrap();
    let account = format!("secrets|{}", home_hash(&f.home));
    let pass = f.keyring.get(SECRETS_SERVICE, &account).unwrap();
    assert!(pass.len() >= 40);
    assert_eq!(live.read().unwrap(), Some(a));
}

#[test]
fn ephemeral_refuses() {
    let f = fixture();
    let live = f.live(StoreMode::Ephemeral, Layout::Direct);
    assert!(live.read().is_err());
    assert!(live.write(&auth("a@x.com", "1")).is_err());
}
