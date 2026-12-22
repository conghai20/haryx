//! `haryx ai ci …` end to end: token accounts in a temp store, a fake `security` that keeps items as
//! files, and a fake `gh` that logs what it was asked to do (argv and stdin), so no secret leaves
//! the machine and the real Keychain is never touched.

// The fakes are `#!/bin/sh` scripts.
#![cfg(unix)]

#[path = "common/exec.rs"]
mod exec;

use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;
use tempfile::TempDir;

const FAKE_SECURITY: &str = r#"#!/bin/sh
dir="$(dirname "$0")/keychain"; mkdir -p "$dir"
if [ "$1" = "-i" ]; then set -- $(cat | tr -d '"'); fi
op="$1"; shift
while [ $# -gt 0 ]; do
  case "$1" in -a) acct="$2"; shift 2;; -s) svc="$2"; shift 2;; -X) hex="$2"; shift 2;; *) shift;; esac
done
f="$dir/$svc.$acct"
case "$op" in
  add-generic-password) printf '%s' "$hex" | xxd -r -p > "$f";;
  find-generic-password) [ -f "$f" ] || exit 44; cat "$f"; echo;;
  delete-generic-password) [ -f "$f" ] || exit 44; rm "$f";;
  *) exit 1;;
esac
"#;

/// Logs each call as `argv | stdin`; fails when `$HOME/gh-fail` exists.
const FAKE_GH: &str = r#"#!/bin/sh
input=""
if [ "$2" = "set" ]; then input=$(cat); fi
echo "$* | $input" >> "$HOME/gh.log"
if [ -f "$HOME/gh-fail" ]; then echo "HTTP 404: Not Found" >&2; exit 1; fi
"#;

/// Logs each call like the fake `gh`; `update` of a variable never `set` fails with a 404, as
/// GitLab does.
const FAKE_GLAB: &str = r#"#!/bin/sh
input=""
if [ "$2" = "set" ] || [ "$2" = "update" ]; then input=$(cat); fi
echo "$* | $input" >> "$HOME/glab.log"
if [ "$2" = "update" ] && [ ! -f "$HOME/glab-var" ]; then
  echo "ERROR: 404 Variable Not Found" >&2; exit 1
fi
if [ "$2" = "set" ]; then touch "$HOME/glab-var"; fi
"#;

const TOKEN_A: &str = "sk-ant-oat01-first_Token-AAAA";
const TOKEN_B: &str = "sk-ant-oat01-second_Token-BBB";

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
        let s = Sandbox {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(s.bin()).unwrap();
        std::fs::create_dir_all(s.store()).unwrap();
        exec::write_exec(&s.dir.path().join("security"), FAKE_SECURITY);
        exec::write_exec(&s.bin().join("gh"), FAKE_GH);
        exec::write_exec(&s.bin().join("glab"), FAKE_GLAB);
        s
    }

    fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    fn store(&self) -> PathBuf {
        self.dir.path().join("store")
    }

    fn run(&self, argv: &[&str], stdin: &str) -> Run {
        use std::io::Write;
        let path = format!(
            "{}:{}",
            self.bin().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut child = Command::new(env!("CARGO_BIN_EXE_haryx"))
            .args(argv)
            .current_dir(self.dir.path())
            .env("HOME", self.dir.path())
            .env("PATH", path)
            .env("HARYX_HOME", self.store())
            .env("CLAUDE_CONFIG_DIR", self.dir.path().join(".claude"))
            .env("HARYX_SECURITY_BIN", self.dir.path().join("security"))
            .env("NO_COLOR", "1")
            .env("HARYX_API_BASE", "http://127.0.0.1:9")
            .env_remove("XDG_DATA_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        let output = child.wait_with_output().unwrap();
        Run {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn ok(&self, argv: &[&str], stdin: &str) -> String {
        let r = self.run(argv, stdin);
        assert_eq!(r.code, 0, "{argv:?}: {}{}", r.out, r.err);
        r.out
    }

    fn add_token(&self, token: &str, email: &str) {
        self.ok(&["add-token", "-", "--email", email], &format!("{token}\n"));
    }

    fn gh_log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("gh.log")).unwrap_or_default()
    }

    fn json(&self, argv: &[&str]) -> Value {
        let out = self.ok(argv, "");
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"))
    }

    /// Give account `num` (signed in as `email`) a fresh stored reading at `pct` percent of its
    /// 5-hour window, in the usage cache the rest of HaryX reads.
    fn set_usage(&self, num: &str, email: &str, pct: f64) {
        let dir = self.store().join("cache");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("usage.json");
        let mut doc: Value = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| serde_json::json!({"schemaVersion": 2, "accounts": {}}));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64();
        doc["accounts"][num] = serde_json::json!({
            "email": email, "organizationUuid": "", "fetchedAt": now,
            "lastGood": {"five_hour": {"pct": pct, "resets_at": null},
                         "seven_day": {"pct": 10.0, "resets_at": null}},
        });
        std::fs::write(path, doc.to_string()).unwrap();
    }
}

#[test]
fn add_pushes_the_token_on_stdin_never_in_argv() {
    let s = Sandbox::new();
    s.add_token(TOKEN_A, "a@example.com");
    let out = s.ok(&["ai", "ci", "add", "https://github.com/Acme/App.git"], "");
    assert!(out.contains("Acme/App:CLAUDE_CODE_OAUTH_TOKEN"), "{out}");
    let log = s.gh_log();
    assert_eq!(
        log.trim(),
        format!("secret set --repo Acme/App -- CLAUDE_CODE_OAUTH_TOKEN | {TOKEN_A}")
    );
    let (argv, _) = log.split_once('|').unwrap();
    assert!(!argv.contains("sk-ant"), "the token never goes in argv");

    let status = s.json(&["ai", "ci", "status", "--json"]);
    let target = &status["targets"][0];
    assert_eq!(target["id"], "Acme/App:CLAUDE_CODE_OAUTH_TOKEN");
    assert_eq!(target["pushedAccount"], "a@example.com");
    assert_eq!(target["lastError"], Value::Null);
    assert_eq!(status["accounts"][0]["credential"], "setup_token");
    assert!(
        !serde_json::to_string(&status).unwrap().contains("sk-ant"),
        "status never prints a token"
    );
}

#[test]
fn gitlab_targets_push_a_masked_variable_with_glab() {
    let s = Sandbox::new();
    s.add_token(TOKEN_A, "a@example.com");
    s.add_token(TOKEN_B, "b@example.com");
    let out = s.ok(
        &[
            "ai",
            "ci",
            "add",
            "https://gitlab.com/acme/backend/api.git",
            "--env",
            "review/*",
        ],
        "",
    );
    let id = "gitlab:acme/backend/api@review/*:CLAUDE_CODE_OAUTH_TOKEN";
    assert!(out.contains(id), "{out}");
    let log = std::fs::read_to_string(s.dir.path().join("glab.log")).unwrap();
    let args = "--repo acme/backend/api --scope review/* --masked --raw -- CLAUDE_CODE_OAUTH_TOKEN";
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        [
            format!("variable update {args} | {TOKEN_A}"),
            format!("variable set {args} | {TOKEN_A}"),
        ],
        "the first push creates the variable"
    );
    assert_eq!(s.gh_log(), "", "a GitLab target never calls gh");

    s.set_usage("1", "a@example.com", 97.0);
    s.set_usage("2", "b@example.com", 10.0);
    let out = s.json(&["ai", "ci", "sync", "--json"]);
    assert_eq!(out["results"][0]["result"], "pushed");
    let log = std::fs::read_to_string(s.dir.path().join("glab.log")).unwrap();
    assert_eq!(
        log.lines().last().unwrap(),
        format!("variable update {args} | {TOKEN_B}"),
        "later pushes update in place"
    );

    let status = s.json(&["ai", "ci", "status", "--json"]);
    assert_eq!(status["targets"][0]["forge"], "gitlab");
    s.ok(&["ai", "ci", "remove", id, "--delete-secret"], "");
    let log = std::fs::read_to_string(s.dir.path().join("glab.log")).unwrap();
    assert_eq!(
        log.lines().last().unwrap(),
        "variable delete --repo acme/backend/api --scope review/* -- CLAUDE_CODE_OAUTH_TOKEN | "
    );
}

#[test]
fn sync_with_nothing_changed_does_not_call_gh() {
    let s = Sandbox::new();
    s.add_token(TOKEN_A, "a@example.com");
    s.ok(&["ai", "ci", "add", "acme/app"], "");
    let before = s.gh_log();
    let out = s.json(&["ai", "ci", "sync", "--json"]);
    assert_eq!(out["results"][0]["result"], "unchanged");
    assert_eq!(s.gh_log(), before);
}

#[test]
fn sync_moves_the_secret_to_the_account_with_quota_left() {
    let s = Sandbox::new();
    s.add_token(TOKEN_A, "a@example.com");
    s.add_token(TOKEN_B, "b@example.com");
    s.ok(&["ai", "ci", "add", "acme/app"], "");
    assert!(
        s.gh_log().contains(TOKEN_A),
        "account 1 first: {}",
        s.gh_log()
    );

    s.set_usage("1", "a@example.com", 97.0);
    s.set_usage("2", "b@example.com", 10.0);
    let out = s.json(&["ai", "ci", "sync", "--json"]);
    let result = &out["results"][0];
    assert_eq!(result["result"], "pushed", "{out}");
    assert_eq!(result["account"], "b@example.com");
    assert_eq!(result["previous"], "a@example.com");
    assert!(s.gh_log().trim_end().ends_with(TOKEN_B), "{}", s.gh_log());
}

#[test]
fn a_failed_push_is_kept_and_exits_1() {
    let s = Sandbox::new();
    s.add_token(TOKEN_A, "a@example.com");
    std::fs::write(s.dir.path().join("gh-fail"), "").unwrap();
    let r = s.run(&["ai", "ci", "add", "acme/app", "--env", "prod"], "");
    assert_eq!(r.code, 1, "{}{}", r.out, r.err);
    assert!(r.out.contains("HTTP 404"), "{}", r.out);
    assert!(s.gh_log().contains("--env prod"), "{}", s.gh_log());

    let status = s.json(&["ai", "ci", "status", "--json"]);
    assert_eq!(status["targets"][0]["lastError"], "HTTP 404: Not Found");
    assert_eq!(status["targets"][0]["pushedAccount"], Value::Null);

    std::fs::remove_file(s.dir.path().join("gh-fail")).unwrap();
    let out = s.json(&["ai", "ci", "sync", "--json"]);
    assert_eq!(out["results"][0]["result"], "pushed");
    let status = s.json(&["ai", "ci", "status", "--json"]);
    assert_eq!(status["targets"][0]["lastError"], Value::Null);
}

#[test]
fn add_refuses_a_browser_login_a_duplicate_and_a_bad_repo() {
    let s = Sandbox::new();
    let none = s.run(&["ai", "ci", "add", "acme/app"], "");
    assert_eq!(none.code, 1);
    assert!(none.err.contains("no setup-token account"), "{}", none.err);

    s.add_token(TOKEN_A, "a@example.com");
    let bad = s.run(&["ai", "ci", "add", "not a repo"], "");
    assert_eq!(bad.code, 1);
    assert!(bad.err.contains("not a GitHub repository"), "{}", bad.err);

    s.ok(&["ai", "ci", "add", "acme/app", "--no-push"], "");
    let twice = s.run(&["ai", "ci", "add", "ACME/app", "--no-push"], "");
    assert_eq!(twice.code, 1);
    assert!(twice.err.contains("already kept"), "{}", twice.err);
    assert_eq!(s.gh_log(), "", "--no-push never calls gh");
}

#[test]
fn remove_deletes_the_secret_only_when_asked() {
    let s = Sandbox::new();
    s.add_token(TOKEN_A, "a@example.com");
    s.ok(&["ai", "ci", "add", "acme/app", "--no-push"], "");
    s.ok(&["ai", "ci", "add", "acme/web", "--no-push"], "");
    s.ok(
        &["ai", "ci", "remove", "acme/app:CLAUDE_CODE_OAUTH_TOKEN"],
        "",
    );
    assert_eq!(s.gh_log(), "");
    s.ok(
        &[
            "ai",
            "ci",
            "rm",
            "acme/web:claude_code_oauth_token",
            "--delete-secret",
        ],
        "",
    );
    assert_eq!(
        s.gh_log().trim(),
        "secret delete --repo acme/web -- CLAUDE_CODE_OAUTH_TOKEN |"
    );
    let status = s.json(&["ai", "ci", "status", "--json"]);
    assert_eq!(status["targets"], serde_json::json!([]));
    let missing = s.run(&["ai", "ci", "remove", "acme/web:X"], "");
    assert_eq!(missing.code, 1);
}

fn contract(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../packages/contracts/haryx")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    keys
}

#[test]
fn json_output_has_the_contract_shape() {
    let s = Sandbox::new();
    s.add_token(TOKEN_A, "a@example.com");
    let added = s.json(&["ai", "ci", "add", "acme/app", "--json"]);
    let sync_fixture = contract("ci-sync.json");
    assert_eq!(
        keys(&added["results"][0]),
        keys(&sync_fixture["results"][0])
    );

    let status = s.json(&["ai", "ci", "status", "--json"]);
    let fixture = contract("ci-status.json");
    assert_eq!(keys(&status), keys(&fixture));
    assert_eq!(keys(&status["targets"][0]), keys(&fixture["targets"][0]));
    assert_eq!(keys(&status["accounts"][0]), keys(&fixture["accounts"][0]));
    assert!(
        !status.to_string().contains(TOKEN_A),
        "status must never carry a token"
    );
}
