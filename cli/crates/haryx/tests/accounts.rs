//! Account-management commands end to end (alias, threshold, priority, map/unmap, disable/enable,
//! unclaimed, swap/move errors). Each run gets a temp HOME and store and a fake `security` binary, so
//! the real store and Keychain are never touched. The switcher logic itself is unit-tested in core.

// TODO(windows): these tests drive fake `#!/bin/sh` binaries; port them to `.cmd` fakes.
#![cfg(unix)]

#[path = "common/exec.rs"]
mod exec;

use std::path::PathBuf;
use std::process::Command;

use serde_json::{Value, json};
use tempfile::TempDir;

struct Sandbox {
    dir: TempDir,
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

impl Sandbox {
    fn new() -> Self {
        let sandbox = Sandbox {
            dir: tempfile::tempdir().unwrap(),
        };
        // A `security` that knows no items: every lookup answers "not found" (exit 44).
        let fake = sandbox.dir.path().join("security");
        exec::write_exec(&fake, "#!/bin/sh\nexit 44\n");
        std::fs::create_dir_all(sandbox.store()).unwrap();
        sandbox.write_roster(json!({
            "activeAccountNumber": 1,
            "lastUpdated": "2024-01-01T00:00:00Z",
            "sequence": [1, 2],
            "accounts": {
                "1": {"email": "account1@example.com", "uuid": "uuid-1", "added": "2024-01-01T00:00:00Z"},
                "2": {"email": "account2@example.com", "uuid": "uuid-2", "added": "2024-01-02T00:00:00Z"},
            },
        }));
        sandbox
    }

    fn store(&self) -> PathBuf {
        self.dir.path().join("store")
    }

    fn write_roster(&self, data: Value) {
        std::fs::write(
            self.store().join("sequence.json"),
            serde_json::to_string_pretty(&data).unwrap(),
        )
        .unwrap();
    }

    fn roster(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.store().join("sequence.json")).unwrap())
            .unwrap()
    }

    fn run(&self, argv: &[&str]) -> Run {
        self.run_with_stdin(argv, "")
    }

    fn run_with_stdin(&self, argv: &[&str], stdin: &str) -> Run {
        use std::io::Write;
        let mut child = Command::new(env!("CARGO_BIN_EXE_haryx"))
            .args(argv)
            .current_dir(self.dir.path())
            .env("HOME", self.dir.path())
            .env("HARYX_HOME", self.store())
            .env("CLAUDE_CONFIG_DIR", self.dir.path().join(".claude"))
            .env("HARYX_SECURITY_BIN", self.dir.path().join("security"))
            .env("NO_COLOR", "1")
            .env("HARYX_API_BASE", "http://127.0.0.1:9")
            .env_remove("XDG_DATA_HOME")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // A command that never reads stdin may already be gone: a broken pipe is not a failure.
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        let output = child.wait_with_output().unwrap();
        Run {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

#[test]
fn alias_set_list_and_unset() {
    let s = Sandbox::new();
    let set = s.run(&["alias", "2", "Dev"]);
    assert_eq!(set.code, 0, "{}", set.err);
    assert_eq!(set.out, "Set alias 'dev' for Account 2\n");
    assert_eq!(s.roster()["accounts"]["2"]["alias"], "dev");

    let list = s.run(&["alias"]);
    assert_eq!(list.out, "Aliases:\n  2: dev (account2@example.com)\n");

    let unset = s.run(&["alias", "dev", "--unset"]);
    assert_eq!(unset.code, 0, "{}", unset.err);
    assert_eq!(unset.out, "Removed alias for Account 2\n");
    assert_eq!(s.run(&["alias"]).out, "No aliases set\n");
}

#[test]
fn group_rename_and_delete_act_on_every_account_in_the_group() {
    let s = Sandbox::new();
    assert_eq!(s.run(&["group", "1", "Work"]).code, 0);
    assert_eq!(s.run(&["group", "2", "Work"]).code, 0);
    assert_eq!(s.run(&["group", "2", "Home"]).code, 0);

    let renamed = s.run(&["group", "--rename", "work", "Office"]);
    assert_eq!(renamed.code, 0, "{}", renamed.err);
    assert_eq!(
        renamed.out,
        "Renamed group 'Work' to 'Office' on 2 accounts\n"
    );
    assert_eq!(
        s.roster()["accounts"]["2"]["groups"],
        json!(["Office", "Home"])
    );

    let deleted = s.run(&["group", "--delete", "Office"]);
    assert_eq!(deleted.code, 0, "{}", deleted.err);
    assert_eq!(deleted.out, "Deleted group 'Office': 2 accounts left it\n");
    assert_eq!(s.run(&["group"]).out, "Groups:\n  Home: 2\n");

    assert_eq!(s.run(&["group", "--delete", "Office"]).code, 1);
    assert_eq!(
        s.run(&["group", "1", "--delete", "Home"]).code,
        2,
        "no account with --delete"
    );
    assert_eq!(
        s.run(&["group", "--rename", "Home"]).code,
        2,
        "--rename needs two names"
    );
    assert_eq!(
        s.run(&["group", "--rename", "A", "B", "--delete", "C"])
            .code,
        2
    );
}

#[test]
fn group_add_list_join_remove_and_unset() {
    let s = Sandbox::new();
    let set = s.run(&["group", "1", " Client A "]);
    assert_eq!(set.code, 0, "{}", set.err);
    assert_eq!(set.out, "Added Account 1 to group 'Client A'\n");
    let join = s.run(&["group", "account2@example.com", "client a"]);
    assert_eq!(join.out, "Added Account 2 to group 'Client A'\n");
    assert_eq!(s.roster()["accounts"]["2"]["group"], "Client A");

    // A second group adds; it does not replace the first.
    let second = s.run(&["group", "1", "Work"]);
    assert_eq!(second.out, "Added Account 1 to group 'Work'\n");
    assert_eq!(
        s.roster()["accounts"]["1"]["groups"],
        json!(["Client A", "Work"])
    );
    assert_eq!(s.roster()["accounts"]["1"]["group"], "Client A");
    let again = s.run(&["group", "1", "WORK"]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert_eq!(again.out, "Account 1 is already in group 'Work'\n");
    assert_eq!(
        s.run(&["group"]).out,
        "Groups:\n  Client A: 1, 2\n  Work: 1\n"
    );

    let listed = s.run(&["list", "--json"]);
    let payload: Value = serde_json::from_str(&listed.out).unwrap();
    assert_eq!(payload["accounts"][0]["group"], "Client A");
    assert_eq!(
        payload["accounts"][0]["groups"],
        json!(["Client A", "Work"])
    );
    assert_eq!(payload["accounts"][1]["groups"], json!(["Client A"]));
    let plain = s.run(&["list"]).out;
    assert!(plain.contains("[Client A, Work]"), "{plain}");

    let removed = s.run(&["group", "1", "--remove", "client a"]);
    assert_eq!(removed.code, 0, "{}", removed.err);
    assert_eq!(removed.out, "Removed Account 1 from group 'Client A'\n");
    assert_eq!(s.roster()["accounts"]["1"]["groups"], json!(["Work"]));
    assert_eq!(s.roster()["accounts"]["1"]["group"], "Work");
    let not_member = s.run(&["group", "1", "--remove", "Client A"]);
    assert_eq!(not_member.code, 1);
    assert!(
        not_member.err.contains("not in group 'Client A'"),
        "{}",
        not_member.err
    );

    let unset = s.run(&["group", "2", "--unset"]);
    assert_eq!(unset.out, "Removed all groups for Account 2\n");
    let rec = &s.roster()["accounts"]["2"];
    assert!(
        rec.get("group").is_none() && rec.get("groups").is_none(),
        "{rec}"
    );
    let listed = s.run(&["list", "--json"]);
    let payload: Value = serde_json::from_str(&listed.out).unwrap();
    assert!(payload["accounts"][1].get("group").is_none());
    assert!(payload["accounts"][1].get("groups").is_none());

    let long = s.run(&["group", "1", &"x".repeat(33)]);
    assert_eq!(long.code, 1);
    assert!(long.err.contains("longer than 32"), "{}", long.err);
    assert_eq!(
        s.run(&["group", "1"]).code,
        2,
        "a name, --remove or --unset is required"
    );
    assert_eq!(s.run(&["group", "1", "A", "--remove", "B"]).code, 2);
    assert_eq!(s.run(&["group", "1", "--unset", "--remove", "B"]).code, 2);
}

#[test]
fn alias_rejects_numeric_name_without_touching_the_roster() {
    let s = Sandbox::new();
    let before = s.roster();
    let run = s.run(&["alias", "1", "42"]);
    assert_eq!(run.code, 1);
    assert!(
        run.err
            .starts_with("Error: alias '42' cannot be purely numeric"),
        "{}",
        run.err
    );
    assert_eq!(s.roster(), before);
}

#[test]
fn unknown_account_is_an_error() {
    let s = Sandbox::new();
    let run = s.run(&["alias", "9", "x"]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("Error: "), "{}", run.err);
}

#[test]
fn threshold_table_and_override() {
    let s = Sandbox::new();
    let table = s.run(&["threshold"]);
    assert_eq!(table.code, 0, "{}", table.err);
    assert!(
        table
            .out
            .starts_with("Switch-away thresholds:\n  global default  ")
    );
    assert!(table.out.ends_with("  No per-account overrides set\n"));

    let set = s.run(&["threshold", "2", "85"]);
    assert_eq!(set.code, 0, "{}", set.err);
    assert!(s.run(&["threshold"]).out.ends_with("  Account-2  85%\n"));

    let unset = s.run(&["threshold", "2", "--unset"]);
    assert_eq!(unset.code, 0, "{}", unset.err);
    assert!(
        s.run(&["threshold"])
            .out
            .ends_with("No per-account overrides set\n")
    );
}

#[test]
fn threshold_out_of_range_names_the_range() {
    let s = Sandbox::new();
    let before = s.roster();
    let run = s.run(&["threshold", "1", "150"]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("between 50 and 99.9"), "{}", run.err);
    assert_eq!(s.roster(), before);
}

#[test]
fn priority_list_and_set() {
    let s = Sandbox::new();
    assert_eq!(s.run(&["priority", "2", "250"]).code, 0);
    let list = s.run(&["priority"]);
    assert_eq!(list.code, 0, "{}", list.err);
    assert!(
        list.out
            .starts_with("Account priorities (higher first; default 0):\n")
    );
    assert!(
        list.out
            .contains("  Account-2  account2@example.com  250\n"),
        "{}",
        list.out
    );
    assert!(
        list.out
            .ends_with("Used only by: haryx ai auto --strategy priority-consume-first\n")
    );
    assert_eq!(s.run(&["priority", "2", "abc"]).code, 1);
}

#[test]
fn map_and_unmap_a_directory() {
    let s = Sandbox::new();
    let project = s.dir.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();
    let path = project.to_str().unwrap();

    let map = s.run(&["map", "2", path]);
    assert_eq!(map.code, 0, "{}", map.err);
    assert!(map.out.starts_with("Mapped "), "{}", map.out);
    assert!(
        map.out.ends_with("→ Account-2 (account2@example.com)\n"),
        "{}",
        map.out
    );

    let remap = s.run(&["map", "1", path]);
    assert!(
        remap.out.contains("(was account2@example.com)"),
        "{}",
        remap.out
    );

    let unmap = s.run(&["unmap", path]);
    assert!(unmap.out.starts_with("Unmapped "), "{}", unmap.out);
    assert!(s.run(&["unmap", path]).out.starts_with("No mapping for "));
}

#[test]
fn disable_and_enable_flag_the_account() {
    let s = Sandbox::new();
    let off = s.run(&["disable", "2"]);
    assert_eq!(off.code, 0, "{}", off.err);
    assert_eq!(s.roster()["accounts"]["2"]["disabled"], true);
    let on = s.run(&["--enable-account", "2"]);
    assert_eq!(on.code, 0, "{}", on.err);
    assert!(s.roster()["accounts"]["2"].get("disabled").is_none());
}

#[test]
fn unclaimed_empty_and_unknown_purge() {
    let s = Sandbox::new();
    assert_eq!(
        s.run(&["unclaimed"]).out,
        "No unclaimed credential entries\n"
    );
    let purge = s.run(&["unclaimed", "--purge", "nope"]);
    assert_eq!(purge.code, 1);
    assert_eq!(purge.err.trim_end(), "Error: no unclaimed entry nope");
    assert_eq!(s.run(&["unclaimed", "--json"]).out, "[]\n");
    let purge = s.run(&["unclaimed", "--purge", "nope", "--json"]);
    assert_eq!(purge.code, 1);
    assert!(purge.out.is_empty());
}

#[test]
fn swap_same_account_is_rejected() {
    let s = Sandbox::new();
    let run = s.run(&["swap", "1", "1"]);
    assert_eq!(run.code, 1);
    assert!(run.err.starts_with("Error: "), "{}", run.err);
}

#[test]
fn list_json_matches_the_contract_shape() {
    let s = Sandbox::new();
    std::fs::create_dir_all(s.dir.path().join(".claude")).unwrap();
    std::fs::write(
        s.dir.path().join(".claude/.claude.json"),
        json!({"oauthAccount": {"emailAddress": "account2@example.com", "organizationUuid": ""}})
            .to_string(),
    )
    .unwrap();
    s.run(&["alias", "2", "work"]);
    let run = s.run(&["list", "--json"]);
    assert_eq!(run.code, 0, "{}", run.err);
    let payload: Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(payload["schemaVersion"], 1);
    assert_eq!(payload["activeAccountNumber"], 2);
    let rows = payload["accounts"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["alias"], "work");
    assert_eq!(rows[1]["active"], true);
    assert_eq!(rows[0]["usageStatus"], "no_credentials");
    let keys: Vec<&str> = rows[0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "number",
            "email",
            "organizationName",
            "organizationUuid",
            "isOrganization",
            "active",
            "usageStatus",
            "usage",
            "shared"
        ]
    );
}

#[test]
fn list_human_view_and_status() {
    let s = Sandbox::new();
    let run = s.run(&["list"]);
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(
        run.out
            .starts_with("Accounts:\n  1: account1@example.com\n"),
        "{}",
        run.out
    );
    assert!(
        run.out.contains("no credentials") || run.out.contains("usage unavailable"),
        "{}",
        run.out
    );

    let status = s.run(&["status"]);
    assert_eq!(status.code, 0, "{}", status.err);
    assert_eq!(status.out, "Status: No active Claude account\n");
    let json = s.run(&["status", "--json"]);
    assert_eq!(
        json.out.trim(),
        "{\n  \"schemaVersion\": 1,\n  \"active\": null\n}"
    );
}

#[test]
fn list_json_without_a_store_is_empty() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    let run = s.run(&["list", "--json"]);
    let payload: Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(
        payload,
        json!({"schemaVersion": 1, "activeAccountNumber": null, "accounts": []})
    );
}

fn login(s: &Sandbox, email: &str, uuid: &str, token: &str) {
    let dir = s.dir.path().join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(".claude.json"),
        json!({"oauthAccount": {"emailAddress": email, "accountUuid": uuid, "organizationUuid": "",
            "organizationName": ""}, "theme": "dark"})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join(".credentials.json"),
        json!({"claudeAiOauth": {"accessToken": token, "refreshToken": format!("rt-{token}"),
            "expiresAt": 9_999_999_999_000_i64}})
        .to_string(),
    )
    .unwrap();
}

fn live_token(s: &Sandbox) -> String {
    let creds: Value = serde_json::from_str(
        &std::fs::read_to_string(s.dir.path().join(".claude/.credentials.json")).unwrap(),
    )
    .unwrap();
    creds["claudeAiOauth"]["accessToken"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn export_takes_several_comma_separated_accounts() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    for (email, uuid, token) in [
        ("a@example.com", "u-a", "at-a"),
        ("b@example.com", "u-b", "at-b"),
        ("c@example.com", "u-c", "at-c"),
    ] {
        login(&s, email, uuid, token);
        assert_eq!(s.run(&["add"]).code, 0);
    }
    let picked = |accounts: &str| -> Vec<String> {
        let out = s.run(&["export", "-", "--account", accounts]);
        assert_eq!(out.code, 0, "{}", out.err);
        let envelope: Value = serde_json::from_str(&out.out).unwrap();
        envelope["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["email"].as_str().unwrap().to_owned())
            .collect()
    };
    // Slot order, duplicates dropped, numbers and emails mixed.
    assert_eq!(
        picked("3, 1,c@example.com"),
        ["a@example.com", "c@example.com"]
    );
    assert_eq!(picked("2"), ["b@example.com"]);

    let unknown = s.run(&["export", "-", "--account", "1,9"]);
    assert_ne!(unknown.code, 0);
    assert!(
        unknown.err.contains("account not found: 9"),
        "{}",
        unknown.err
    );
    let empty = s.run(&["export", "-", "--account", " , "]);
    assert_ne!(empty.code, 0);
}

#[test]
fn add_then_switch_round_trip() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    login(&s, "a@example.com", "u-a", "at-a");
    assert_eq!(s.run(&["add"]).code, 0);
    login(&s, "b@example.com", "u-b", "at-b");
    assert_eq!(s.run(&["add"]).code, 0);

    let rotate = s.run(&["switch"]);
    assert_eq!(rotate.code, 0, "{}", rotate.err);
    assert!(
        rotate
            .out
            .starts_with("Switched to Account-1 (a@example.com)"),
        "{}",
        rotate.out
    );
    assert_eq!(live_token(&s), "at-a");
    let config: Value = serde_json::from_str(
        &std::fs::read_to_string(s.dir.path().join(".claude/.claude.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(config["oauthAccount"]["emailAddress"], "a@example.com");
    assert_eq!(
        config["theme"], "dark",
        "the rest of .claude.json is left alone"
    );

    let to_b = s.run(&["switch", "2", "--json"]);
    let payload: Value = serde_json::from_str(&to_b.out).unwrap();
    assert_eq!(payload["switched"], true);
    assert_eq!(
        payload["from"],
        json!({"number": 1, "email": "a@example.com"})
    );
    assert_eq!(
        payload["to"],
        json!({"number": 2, "email": "b@example.com"})
    );
    assert_eq!(live_token(&s), "at-b");

    let again = s.run(&["switch", "2", "--json"]);
    let payload: Value = serde_json::from_str(&again.out).unwrap();
    assert_eq!(payload["reason"], "already-active");
}

#[test]
fn switch_with_one_account_says_so() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    login(&s, "a@example.com", "u-a", "at-a");
    s.run(&["add"]);
    let run = s.run(&["switch", "--json"]);
    let payload: Value = serde_json::from_str(&run.out).unwrap();
    assert_eq!(payload["reason"], "only-one-account");
}

#[test]
fn purge_removes_the_store_but_not_the_live_login() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    login(&s, "a@example.com", "u-a", "at-a");
    s.run(&["add"]);
    let output = Command::new(env!("CARGO_BIN_EXE_haryx"))
        .arg("purge")
        .env("HOME", s.dir.path())
        .env("HARYX_HOME", s.store())
        .env("CLAUDE_CONFIG_DIR", s.dir.path().join(".claude"))
        .env("HARYX_SECURITY_BIN", s.dir.path().join("security"))
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"y\n")?;
            child.wait_with_output()
        })
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(out.contains("Purge complete."), "{out}");
    assert!(!s.store().exists());
    assert_eq!(live_token(&s), "at-a");
}

#[test]
fn import_from_cswap_copies_accounts_and_settings() {
    let s = Sandbox::new();
    // A cswap store has the same on-disk layout; build one at cswap's legacy location.
    let cswap = s.dir.path().join(".claude-swap-backup");
    let run_in = |store: &std::path::Path, argv: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_haryx"))
            .args(argv)
            .env("HOME", s.dir.path())
            .env("HARYX_HOME", store)
            .env("CLAUDE_CONFIG_DIR", s.dir.path().join(".claude"))
            .env("HARYX_SECURITY_BIN", s.dir.path().join("security"))
            .env("HARYX_API_BASE", "http://127.0.0.1:9")
            .env("NO_COLOR", "1")
            .env_remove("XDG_DATA_HOME")
            .output()
            .unwrap()
    };
    login(&s, "a@example.com", "u-a", "at-a");
    run_in(&cswap, &["add", "--alias", "work"]);
    login(&s, "b@example.com", "u-b", "at-b");
    run_in(&cswap, &["add"]);
    std::fs::write(
        cswap.join("settings.json"),
        r#"{"schemaVersion":1,"autoswitch":{"threshold":88}}"#,
    )
    .unwrap();
    // cswap's last reading for b (its slot 2) and b's plan: both carry over by identity.
    let fetched = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        - 600.0;
    std::fs::create_dir_all(cswap.join("cache")).unwrap();
    std::fs::write(
        cswap.join("cache/usage.json"),
        json!({"schemaVersion": 2, "accounts": {"2": {
            "email": "b@example.com", "organizationUuid": "", "fetchedAt": fetched,
            "lastGood": {"five_hour": {"pct": 94.0, "resets_at": null},
                         "seven_day": {"pct": 90.0, "resets_at": null}}}}})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        cswap.join("cache/subscription_plans.json"),
        json!({"b@example.com\n": {"plan": {"tier": "default_claude_max_5x",
            "organizationType": "claude_max", "billingType": "stripe_subscription",
            "subscriptionStatus": "active", "planDisplayName": null}, "fetchedAt": fetched}})
        .to_string(),
    )
    .unwrap();

    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    let out = s.run(&["import", "--from-cswap"]);
    assert_eq!(out.code, 0, "{}", out.err);
    assert!(
        out.err
            .contains("Done: 2 imported, 0 overwritten, 0 skipped"),
        "{}",
        out.err
    );
    assert_eq!(s.roster()["accounts"]["1"]["alias"], "work");
    assert!(
        out.err
            .contains("Carried over cswap's last usage for 1 account(s) and 1 plan record(s)"),
        "{}",
        out.err
    );
    let listed = s.run(&["list"]);
    assert!(listed.out.contains("· Max 5x"), "{}", listed.out);
    assert!(listed.out.contains("5h:  94%"), "{}", listed.out);
    assert_eq!(
        s.run(&["config", "get", "autoswitch.threshold"]).out.trim(),
        "88"
    );
    assert!(
        cswap.join("sequence.json").exists(),
        "the cswap store is only read"
    );

    // Round trip through an export file: everything already present is skipped.
    assert_eq!(s.run(&["group", "1", "Work"]).code, 0);
    assert_eq!(s.run(&["group", "1", "Home"]).code, 0);
    let file = s.dir.path().join("backup.json");
    assert_eq!(s.run(&["export", file.to_str().unwrap()]).code, 0);
    let exported: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(exported["accounts"][0]["group"], "Work");
    assert_eq!(exported["accounts"][0]["groups"], json!(["Work", "Home"]));
    let fresh = Sandbox::new();
    std::fs::remove_file(fresh.store().join("sequence.json")).unwrap();
    let imported = fresh.run(&["import", file.to_str().unwrap()]);
    assert_eq!(imported.code, 0, "{}", imported.err);
    assert_eq!(fresh.roster()["accounts"]["1"]["group"], "Work");
    assert_eq!(
        fresh.roster()["accounts"]["1"]["groups"],
        json!(["Work", "Home"])
    );
    let again = s.run(&["import", file.to_str().unwrap()]);
    assert!(
        again
            .err
            .contains("Done: 0 imported, 0 overwritten, 2 skipped"),
        "{}",
        again.err
    );
}

fn events(out: &str) -> Vec<Value> {
    out.lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

#[test]
fn auto_once_without_a_live_login_reports_no_active_account() {
    let s = Sandbox::new();
    let run = s.run(&["auto", "--once", "--json"]);
    assert_eq!(run.code, 2, "{}", run.err);
    let events = events(&run.out);
    assert_eq!(events[0]["event"], "poll");
    assert_eq!(events[0]["schemaVersion"], 1);
    assert_eq!(events[0]["active"], Value::Null);
    assert_eq!(events[1]["event"], "no-switch");
    assert_eq!(events[1]["reason"], "no-active-account");
    assert!(
        run.out
            .starts_with("{\"schemaVersion\": 1, \"event\": \"poll\""),
        "Python json.dumps separators: {}",
        run.out
    );
}

#[test]
fn auto_once_counts_unknown_usage_then_fails_over() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    login(&s, "a@example.com", "u-a", "at-a");
    assert_eq!(s.run(&["add"]).code, 0);
    login(&s, "b@example.com", "u-b", "at-b");
    assert_eq!(s.run(&["add"]).code, 0);

    for tick in 1..=2 {
        let run = s.run(&["auto", "--once", "--json"]);
        assert_eq!(run.code, 2, "{}", run.err);
        let last = events(&run.out).pop().unwrap();
        assert_eq!(last["reason"], "active-usage-unknown");
        assert_eq!(last["detail"], format!("{tick}/3 before failover"));
    }
    let state: Value = serde_json::from_str(
        &std::fs::read_to_string(s.store().join("autoswitch_state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["unhealthyTicks"], 2);
    assert_eq!(state["healthAccount"], "2");

    // Third unknown tick fails over, but no candidate has readable usage either.
    let run = s.run(&["auto", "--once", "--json"]);
    assert_eq!(run.code, 3, "{}", run.out);
    let last = events(&run.out).pop().unwrap();
    assert_eq!(last["reason"], "no-comparison");
    assert_eq!(live_token(&s), "at-b", "nothing switched");
}

#[test]
fn auto_once_human_lines_are_timestamped() {
    let s = Sandbox::new();
    let run = s.run(&["auto", "--once"]);
    assert_eq!(run.code, 2);
    let lines: Vec<&str> = run.out.lines().collect();
    assert!(
        lines[0].ends_with("  poll: no active account"),
        "{}",
        run.out
    );
    assert!(
        lines[1]
            .contains("no switch: no-active-account (log in and run 'haryx --add-account' first)")
    );
}

/// Start `haryx auto` in the background from a shell that exits at once (re-parenting auto), and
/// report whether it is still alive a few seconds later.
fn orphaned_auto_survives(s: &Sandbox, exit_with_parent: bool) -> bool {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(r#""$0" auto --interval 15 >/dev/null 2>&1 & echo $!"#)
        .arg(env!("CARGO_BIN_EXE_haryx"))
        .env("HOME", s.dir.path())
        .env("HARYX_HOME", s.store())
        .env("CLAUDE_CONFIG_DIR", s.dir.path().join(".claude"))
        .env("HARYX_SECURITY_BIN", s.dir.path().join("security"))
        .env("HARYX_API_BASE", "http://127.0.0.1:9")
        .env_remove("XDG_DATA_HOME");
    if exit_with_parent {
        cmd.env("HARYX_EXIT_WITH_PARENT", "1");
    } else {
        cmd.env_remove("HARYX_EXIT_WITH_PARENT");
    }
    let out = cmd.output().unwrap();
    let pid: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    let alive = |pid: i32| {
        // SAFETY: signal 0 only checks that the process exists; it sends nothing.
        unsafe { libc::kill(pid, 0) == 0 }
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline && alive(pid) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let survived = alive(pid);
    if survived {
        // SAFETY: terminating the test's own child process.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    survived
}

#[test]
fn auto_started_by_an_app_stops_when_the_app_is_gone() {
    let s = Sandbox::new();
    assert!(
        !orphaned_auto_survives(&s, true),
        "HARYX_EXIT_WITH_PARENT=1 ends an orphaned loop"
    );
    assert!(
        orphaned_auto_survives(&s, false),
        "a plain background `haryx auto` keeps running"
    );
}

#[test]
fn continuing_an_unknown_session_changes_nothing() {
    let s = Sandbox::new();
    let run = s.run(&["ai", "sessions", "continue", "999999", "--to", "2"]);
    assert_eq!(run.code, 1);
    assert!(
        run.err.contains("no running Claude Code session"),
        "{}",
        run.err
    );
    let json = s.run(&["ai", "sessions", "continue", "999999", "--json"]);
    assert_eq!(json.code, 1);
    let v: Value = serde_json::from_str(&json.out).unwrap();
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no running")
    );
    assert_eq!(s.roster()["activeAccountNumber"], 1, "no switch happened");
}

#[test]
fn setup_token_replacing_the_live_browser_login_keeps_its_settings_and_goes_live() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    login(&s, "b@example.com", "u-b", "at-b");
    assert_eq!(s.run(&["add"]).code, 0);
    // a@ signs in through a Team organization, as a browser login does.
    login(&s, "a@example.com", "u-a", "at-a");
    let config = s.dir.path().join(".claude/.claude.json");
    let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    cfg["oauthAccount"]["organizationUuid"] = json!("org-a");
    cfg["oauthAccount"]["organizationName"] = json!("Team A");
    std::fs::write(&config, cfg.to_string()).unwrap();
    assert_eq!(s.run(&["add"]).code, 0);
    let project = s.dir.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();
    for argv in [
        &["alias", "2", "work"][..],
        &["group", "2", "Team"],
        &["priority", "2", "5"],
        &["map", "2", project.to_str().unwrap()],
    ] {
        let r = s.run(argv);
        assert_eq!(r.code, 0, "{argv:?}: {}", r.err);
    }
    assert_eq!(s.roster()["activeAccountNumber"], 2);

    let token = "sk-ant-oat01-replacement_Token-AA";
    let replace = s.run_with_stdin(
        &["add-token", "-", "--slot", "2", "--email", "a@example.com"],
        &format!("{token}\ny\n"),
    );
    assert_eq!(replace.code, 0, "{}{}", replace.out, replace.err);
    assert!(
        replace.out.contains("Replaced Account 2: a@example.com"),
        "{}",
        replace.out
    );

    let record = &s.roster()["accounts"]["2"];
    assert_eq!(record["email"], "a@example.com");
    assert_eq!(record["organizationUuid"], "");
    assert_eq!(record["alias"], "work");
    assert_eq!(record["groups"], json!(["Team"]));
    assert_eq!(record["priority"], 5);
    let mappings: Value =
        serde_json::from_str(&std::fs::read_to_string(s.store().join("mappings.json")).unwrap())
            .unwrap();
    let entries: Vec<&Value> = mappings["mappings"].as_object().unwrap().values().collect();
    assert_eq!(entries.len(), 1, "{mappings}");
    assert_eq!(entries[0]["email"], "a@example.com");
    assert_eq!(entries[0]["organizationUuid"], "");

    // The token is the live login now, and a round trip keeps it in its slot.
    assert_eq!(live_token(&s), token);
    assert_eq!(s.run(&["switch", "1"]).code, 0);
    assert_eq!(live_token(&s), "at-b");
    let back = s.run(&["switch", "2"]);
    assert_eq!(back.code, 0, "{}", back.err);
    assert_eq!(live_token(&s), token);
}

/// Sign `email` in through an organization, as a Team browser login does.
fn login_in_org(s: &Sandbox, email: &str, uuid: &str, token: &str, org: &str) {
    login(s, email, uuid, token);
    let config = s.dir.path().join(".claude/.claude.json");
    let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    cfg["oauthAccount"]["organizationUuid"] = json!(org);
    cfg["oauthAccount"]["organizationName"] = json!("Team");
    std::fs::write(&config, cfg.to_string()).unwrap();
}

fn slots_of(s: &Sandbox, email: &str) -> Vec<String> {
    let roster = s.roster();
    let mut slots: Vec<String> = roster["accounts"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, a)| {
            a["email"]
                .as_str()
                .is_some_and(|e| e.eq_ignore_ascii_case(email))
        })
        .map(|(num, _)| num.clone())
        .collect();
    slots.sort();
    slots
}

#[test]
fn setup_token_for_a_browser_login_email_merges_into_its_slot() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    login(&s, "b@example.com", "u-b", "at-b");
    assert_eq!(s.run(&["add"]).code, 0);
    login_in_org(&s, "a@example.com", "u-a", "at-a", "org-a");
    assert_eq!(s.run(&["add", "--alias", "work"]).code, 0);
    assert_eq!(s.run(&["switch", "1"]).code, 0);

    let add = s.run_with_stdin(
        &["add-token", "-", "--email", "A@Example.com"],
        "sk-ant-oat01-merged_Token-AA\n",
    );
    assert_eq!(add.code, 0, "{}{}", add.out, add.err);
    assert!(
        add.out.contains("Replaced Account 2: a@example.com"),
        "{}",
        add.out
    );
    assert_eq!(slots_of(&s, "a@example.com"), vec!["2"]);
    let record = &s.roster()["accounts"]["2"];
    assert_eq!(record["email"], "a@example.com");
    assert_eq!(record["organizationUuid"], "");
    assert_eq!(record["alias"], "work");
}

#[test]
fn setup_token_matches_an_existing_token_email_whatever_its_case() {
    let s = Sandbox::new();
    let first = s.run_with_stdin(
        &["add-token", "-", "--email", "t@example.com"],
        "sk-ant-oat01-first_Token-AA\n",
    );
    assert_eq!(first.code, 0, "{}", first.err);
    let again = s.run_with_stdin(
        &["add-token", "-", "--email", "T@Example.COM"],
        "sk-ant-oat01-second_Token-AA\n",
    );
    assert_eq!(again.code, 0, "{}", again.err);
    assert!(again.out.contains("Updated token"), "{}", again.out);
    assert_eq!(slots_of(&s, "t@example.com"), vec!["3"]);
}

#[test]
fn browser_login_for_a_setup_token_email_merges_into_its_slot() {
    let s = Sandbox::new();
    let token = s.run_with_stdin(
        &["add-token", "-", "--email", "n@example.com"],
        "sk-ant-oat01-token_Only-AA\n",
    );
    assert_eq!(token.code, 0, "{}", token.err);
    assert_eq!(s.run(&["alias", "3", "nhan"]).code, 0);

    login_in_org(&s, "N@example.com", "u-n", "at-n", "org-n");
    let add = s.run(&["add"]);
    assert_eq!(add.code, 0, "{}{}", add.out, add.err);
    assert_eq!(slots_of(&s, "n@example.com"), vec!["3"]);
    let record = &s.roster()["accounts"]["3"];
    assert_eq!(record["email"], "N@example.com");
    assert_eq!(record["organizationUuid"], "org-n");
    assert_eq!(record["alias"], "nhan");
    assert_eq!(s.roster()["activeAccountNumber"], 3);
}

#[test]
fn setup_token_for_an_email_in_several_orgs_asks_for_a_slot() {
    let s = Sandbox::new();
    std::fs::remove_file(s.store().join("sequence.json")).unwrap();
    login_in_org(&s, "a@example.com", "u-a", "at-a", "org-1");
    assert_eq!(s.run(&["add"]).code, 0);
    login_in_org(&s, "a@example.com", "u-a", "at-a2", "org-2");
    assert_eq!(s.run(&["add"]).code, 0);
    let add = s.run_with_stdin(
        &["add-token", "-", "--email", "a@example.com"],
        "sk-ant-oat01-ambiguous_Token-AA\n",
    );
    assert_ne!(add.code, 0);
    assert!(add.err.contains("--slot"), "{}", add.err);
    assert_eq!(slots_of(&s, "a@example.com"), vec!["1", "2"]);
}

#[test]
fn a_codex_account_added_while_codex_is_signed_out_becomes_live() {
    let s = Sandbox::new();
    let auth = s.dir.path().join(".codex/auth.json");
    let add = |key: &str| s.run_with_stdin(&["ai", "--provider", "codex", "add-key", "-"], key);

    let first = add("sk-proj-first0000111122223333\n");
    assert_eq!(first.code, 0, "{}", first.err);
    assert!(first.out.contains("Codex now uses it."), "{}", first.out);
    let live = std::fs::read_to_string(&auth).unwrap();
    assert!(live.contains("sk-proj-first0000111122223333"));

    // Codex is signed in now: a second account waits for a switch.
    let second = add("sk-proj-second000111122223333\n");
    assert_eq!(second.code, 0, "{}", second.err);
    assert!(second.out.contains("Switch to it"), "{}", second.out);
    assert_eq!(std::fs::read_to_string(&auth).unwrap(), live);
}

#[test]
fn the_accounts_feed_lists_every_provider_in_one_shape() {
    let s = Sandbox::new();
    let added = s.run_with_stdin(
        &[
            "ai",
            "--provider",
            "codex",
            "add-key",
            "--alias",
            "api",
            "-",
        ],
        "sk-proj-feed00001111222233334444\n",
    );
    assert_eq!(added.code, 0, "{}", added.err);

    let out = s.run_with_stdin(&["ai", "accounts", "--only", "claude,codex", "--json"], "");
    assert_eq!(out.code, 0, "{}", out.err);
    let feed: serde_json::Value = serde_json::from_str(&out.out).unwrap();
    let ids: Vec<&str> = feed["providers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["claude", "codex"]);
    let codex = feed["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["provider"] == "codex")
        .unwrap();
    assert_eq!(codex["id"], "codex:1");
    assert_eq!(codex["label"], "api");
    assert_eq!(codex["active"], true);
    assert_eq!(codex["credential"], "api_key");
    assert_eq!(codex["extras"]["keyHint"], "4444");
    assert!(!out.out.contains("sk-proj-feed"), "no key in the feed");
}

#[test]
fn codex_auto_switch_threshold_must_be_between_50_and_100() {
    let s = Sandbox::new();
    let set = |t: &str| s.run(&["ai", "--provider", "codex", "auto", "--threshold", t]);

    let low = set("10");
    assert_ne!(low.code, 0, "{}", low.out);
    assert!(low.err.contains("between 50 and 100"), "{}", low.err);
    assert_eq!(set("100").code, 0);
    assert_eq!(set("75").code, 0);
}

#[test]
fn grok_and_copilot_auto_switch_settings_round_trip_and_zed_has_none() {
    let s = Sandbox::new();
    let low = s.run(&["ai", "--provider", "grok", "auto", "--threshold", "10"]);
    assert_ne!(low.code, 0, "{}", low.out);
    assert!(low.err.contains("between 50 and 100"), "{}", low.err);

    let set = s.run(&[
        "ai",
        "--provider",
        "copilot",
        "auto",
        "off",
        "--threshold",
        "80",
        "--json",
    ]);
    assert_eq!(set.code, 0, "{}", set.err);
    let v: Value = serde_json::from_str(&set.out).unwrap();
    assert_eq!(v["provider"], "copilot");
    assert_eq!(v["autoSwitch"], false);
    assert_eq!(v["threshold"], 80.0);
    let shown = s.run(&["ai", "--provider", "copilot", "auto", "--json"]);
    let v: Value = serde_json::from_str(&shown.out).unwrap();
    assert_eq!(v["threshold"], 80.0, "kept");

    let zed = s.run(&["ai", "--provider", "zed", "auto"]);
    assert_ne!(zed.code, 0);
    assert!(zed.err.contains("not available for Zed"), "{}", zed.err);
}
