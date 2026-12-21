//! CI secrets (`haryx ai ci …`): keep a GitHub Actions secret filled with the token account that has
//! the most quota left. The UI never sends arguments: it names one [`CiAction`] with typed values,
//! each value is checked here, and the argv is built from fixed words, so nothing typed can become a
//! flag or another command. The CLI pushes through the user's `gh`; no token passes through here.
//!
//! While the last status had targets, [`start_loop`] runs `ai ci sync` every [`SYNC_EVERY`], so the
//! secret follows the best account with no window open, and a secret that moved to another account
//! posts a notification. The answer is the CLI's JSON object, or `{"ok": false, "code", "message"}`
//! (as `team`), which `src/lib/ci.ts` reads.

use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::cli::{DEFAULT_TIMEOUT, Output};
use crate::state::AppState;

/// How often the background sync runs while there are targets.
pub const SYNC_EVERY: Duration = Duration::from_secs(5 * 60);
/// The first background read after launch: soon, but off the startup path.
const FIRST_CHECK: Duration = Duration::from_secs(30);
/// A push goes through `gh` once per target; give a few of them room.
const PUSH_TIMEOUT: Duration = Duration::from_secs(180);
/// GitHub's own limits: owner 39, repository 100, environment and secret names 255.
const MAX_REPO: usize = 200;
const MAX_NAME: usize = 255;
const MAX_GROUP: usize = 64;
const MAX_EMAIL: usize = 254;
const MAX_TARGET: usize = 600;
const GITHUB: &str = "https://github.com/";

/// One `haryx ai ci` command the UI may run.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CiAction {
    Status,
    Add {
        repo: String,
        #[serde(default)]
        environment: Option<String>,
        #[serde(default)]
        secret: Option<String>,
        /// Pin one account (its number or email) instead of following the best one.
        #[serde(default)]
        account: Option<String>,
        /// Follow the best account inside this group only.
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        no_push: bool,
    },
    Remove {
        target: String,
        #[serde(default)]
        delete_secret: bool,
    },
    Sync {
        #[serde(default)]
        target: Option<String>,
        #[serde(default)]
        force: bool,
    },
}

impl CiAction {
    /// The argv after `haryx`, or why a value was refused.
    pub fn argv(&self) -> Result<Vec<String>, String> {
        let mut a: Vec<String> = vec!["ai".into(), "ci".into()];
        let mut push = |words: &[&str]| a.extend(words.iter().map(|w| (*w).to_string()));
        match self {
            CiAction::Status => push(&["status"]),
            CiAction::Add {
                repo: r,
                environment,
                secret: s,
                account: acct,
                group: g,
                no_push,
            } => {
                let r = repo(r)?;
                push(&["add", &r]);
                if let Some(e) = filled(environment) {
                    push(&["--env", env(e)?]);
                }
                if let Some(s) = filled(s) {
                    push(&["--secret", secret(s)?]);
                }
                match (filled(acct), filled(g)) {
                    (Some(_), Some(_)) => {
                        return Err("Pin an account or pick a group, not both.".into());
                    }
                    (Some(x), None) => push(&["--account", account(x)?]),
                    (None, Some(x)) => push(&["--group", group(x)?]),
                    (None, None) => {}
                }
                if *no_push {
                    push(&["--no-push"]);
                }
            }
            CiAction::Remove {
                target: t,
                delete_secret,
            } => {
                push(&["remove", target(t)?]);
                if *delete_secret {
                    push(&["--delete-secret"]);
                }
            }
            CiAction::Sync { target: t, force } => {
                push(&["sync"]);
                if let Some(t) = filled(t) {
                    push(&[target(t)?]);
                }
                if *force {
                    push(&["--force"]);
                }
            }
        }
        a.push("--json".into());
        Ok(a)
    }

    fn timeout(&self) -> Duration {
        match self {
            CiAction::Status => DEFAULT_TIMEOUT,
            _ => PUSH_TIMEOUT,
        }
    }
}

/// An optional field the user left empty is absent.
fn filled(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

fn plain(value: &str) -> bool {
    !value.starts_with('-') && !value.chars().any(char::is_control)
}

/// `OWNER/REPO`, or its GitHub URL turned into that.
fn repo(value: &str) -> Result<String, String> {
    let value = value.trim();
    let bare = value
        .strip_prefix(GITHUB)
        .unwrap_or(value)
        .trim_end_matches('/');
    let bare = bare.strip_suffix(".git").unwrap_or(bare);
    let ok = bare.len() <= MAX_REPO
        && bare.split_once('/').is_some_and(|(owner, name)| {
            let owner_ok = !owner.is_empty()
                && !owner.starts_with('-')
                && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            let name_ok = !name.is_empty()
                && !name.starts_with('-')
                && name != "."
                && name != ".."
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
            owner_ok && name_ok
        });
    ok.then(|| bare.to_owned())
        .ok_or_else(|| "Enter the repository as OWNER/REPO.".into())
}

/// A deployment environment's name, as GitHub takes it.
fn env(value: &str) -> Result<&str, String> {
    let ok = value.len() <= MAX_NAME
        && plain(value)
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '));
    ok.then_some(value)
        .ok_or_else(|| "Environment names use letters, digits, spaces, - _ and . only.".into())
}

/// A secret name: letters, digits and _, not starting with a digit (GitHub's rule).
fn secret(value: &str) -> Result<&str, String> {
    let ok = value.len() <= MAX_NAME
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then_some(value).ok_or_else(|| {
        "Secret names use letters, digits and _ only, and can't start with a digit.".into()
    })
}

/// An account as the CLI takes it: its slot number or its email.
fn account(value: &str) -> Result<&str, String> {
    if value.len() <= 4 && value.chars().all(|c| c.is_ascii_digit()) {
        return Ok(value);
    }
    let ok = value.len() <= MAX_EMAIL
        && plain(value)
        && !value.chars().any(char::is_whitespace)
        && value.split_once('@').is_some_and(|(user, host)| {
            !user.is_empty() && !host.is_empty() && !host.contains('@')
        });
    ok.then_some(value)
        .ok_or_else(|| "Not a valid account.".into())
}

fn group(value: &str) -> Result<&str, String> {
    let ok = value.chars().count() <= MAX_GROUP && plain(value);
    ok.then_some(value)
        .ok_or_else(|| "Not a valid group.".into())
}

/// A target's id (`owner/repo[@env]:SECRET`) or its bare repo, from the CLI's own status.
fn target(value: &str) -> Result<&str, String> {
    let value = value.trim();
    let ok = !value.is_empty() && value.len() <= MAX_TARGET && plain(value);
    ok.then_some(value)
        .ok_or_else(|| "Not a valid target.".into())
}

fn failure(code: &str, message: &str) -> Value {
    json!({ "ok": false, "code": code, "message": message })
}

/// The CLI's answer as the UI reads it. `add` and `sync` exit 1 when a push failed yet still print
/// their results (the failure is in them), so a JSON object of results counts as an answer whatever
/// the exit code; anything else that failed becomes `{"ok": false, "code", "message"}`.
pub fn outcome(out: &Output) -> Value {
    let parsed = serde_json::from_str::<Value>(out.stdout.trim())
        .ok()
        .filter(Value::is_object);
    let Some(value) = parsed else {
        let message = if out.success() {
            "haryx printed no answer.".to_owned()
        } else {
            out.error_message()
        };
        return failure("local", &message);
    };
    if value.get("ok").and_then(Value::as_bool) == Some(false) {
        return value;
    }
    if let Some(error) = value.get("error").filter(|e| !e.is_null()) {
        let code = error.get("code").and_then(Value::as_str).unwrap_or("local");
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| out.error_message());
        return failure(code, &message);
    }
    if out.success() || value.get("results").is_some_and(Value::is_array) {
        value
    } else {
        failure("local", &out.error_message())
    }
}

/// The target's repo and environment, without the secret name: `acme/app`, `acme/site@prod`.
fn place(target_id: &str) -> &str {
    target_id
        .rsplit_once(':')
        .map_or(target_id, |(head, _)| head)
}

/// "CI secret acme/app now uses b@example.com" for each secret a sync moved to another account.
/// A first push (no `previous`) and an unchanged secret say nothing; failures show in the pane only.
pub fn notices(sync: &Value) -> Vec<String> {
    sync.get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| r.get("result").and_then(Value::as_str) == Some("pushed"))
        .filter_map(|r| {
            let id = r.get("target").and_then(Value::as_str)?;
            let account = r.get("account").and_then(Value::as_str)?;
            let previous = r.get("previous").and_then(Value::as_str)?;
            (previous != account).then(|| format!("CI secret {} now uses {account}", place(id)))
        })
        .collect()
}

/// Whether a status lists any target: the background sync runs only then.
fn has_targets(status: &Value) -> bool {
    status
        .get("targets")
        .and_then(Value::as_array)
        .is_some_and(|t| !t.is_empty())
}

/// The last status read (by the pane or the loop), so the loop knows whether a sync is worth running.
#[derive(Default)]
pub struct CiWatch {
    last: Mutex<Option<Value>>,
}

impl CiWatch {
    /// `None` until a status was read.
    fn has_targets(&self) -> Option<bool> {
        self.last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(has_targets)
    }

    fn keep(&self, status: &Value) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(status.clone());
    }
}

fn is_status(doc: &Value) -> bool {
    doc.get("targets").is_some_and(Value::is_array)
}

fn run(app: &AppHandle, action: &CiAction) -> Value {
    let argv = match action.argv() {
        Ok(argv) => argv,
        Err(message) => return failure("invalid", &message),
    };
    let cli = match app.state::<std::sync::Arc<AppState>>().cli() {
        Ok(cli) => cli,
        Err(e) => return failure("local", &e),
    };
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    let doc = match cli.run(&args, None, &[], action.timeout()) {
        Ok(out) => outcome(&out),
        Err(e) => failure("local", &e.to_string()),
    };
    if is_status(&doc) {
        app.state::<CiWatch>().keep(&doc);
    }
    doc
}

/// One background round: sync when the last status had targets, then send the fresh status and
/// the results to every window and post the secrets that moved.
fn tick(app: &AppHandle) {
    // A local file read: picks up targets added from the CLI since the last look.
    if app.state::<CiWatch>().has_targets() != Some(true) {
        let _ = run(app, &CiAction::Status);
    }
    if app.state::<CiWatch>().has_targets() != Some(true) {
        return;
    }
    let sync = run(
        app,
        &CiAction::Sync {
            target: None,
            force: false,
        },
    );
    let status = run(app, &CiAction::Status);
    let _ = app.emit("ci", json!({ "status": status, "sync": sync }));
    if !app
        .state::<std::sync::Arc<AppState>>()
        .prefs()
        .notify_auto_switch
    {
        return;
    }
    for body in notices(&sync) {
        crate::notify::show(app, "CI secret moved", &body);
    }
}

/// Keep the secrets current every [`SYNC_EVERY`] while there are targets, even with no window open.
pub fn start_loop(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            tick(&app);
            std::thread::sleep(SYNC_EVERY);
        }
    });
}

/// Run one `haryx ai ci` command. Refused values come back as `invalid` and never reach the CLI.
#[tauri::command]
pub async fn ci(app: AppHandle, action: CiAction) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || run(&app, &action))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = include_str!("../../../../packages/contracts/haryx/ci-status.json");
    const SYNC: &str = include_str!("../../../../packages/contracts/haryx/ci-sync.json");

    fn parse(json: &str) -> CiAction {
        serde_json::from_str(json).unwrap()
    }

    fn argv(json: &str) -> Vec<String> {
        parse(json).argv().unwrap()
    }

    fn refused(json: &str) -> bool {
        parse(json).argv().is_err()
    }

    fn out(status: i32, stdout: &str, stderr: &str) -> Output {
        Output {
            status,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    #[test]
    fn builds_each_command_from_fixed_words() {
        assert_eq!(
            argv(r#"{"action":"status"}"#),
            ["ai", "ci", "status", "--json"]
        );
        assert_eq!(
            argv(r#"{"action":"add","repo":"acme/app"}"#),
            ["ai", "ci", "add", "acme/app", "--json"]
        );
        assert_eq!(
            argv(
                r#"{"action":"add","repo":"https://github.com/acme/site.git","environment":"prod","secret":"MY_TOKEN","group":"ci","noPush":true}"#
            ),
            [
                "ai",
                "ci",
                "add",
                "acme/site",
                "--env",
                "prod",
                "--secret",
                "MY_TOKEN",
                "--group",
                "ci",
                "--no-push",
                "--json"
            ]
        );
        assert_eq!(
            argv(
                r#"{"action":"add","repo":"acme/app","account":"b@example.com","environment":" ","secret":""}"#
            ),
            [
                "ai",
                "ci",
                "add",
                "acme/app",
                "--account",
                "b@example.com",
                "--json"
            ]
        );
        assert_eq!(
            argv(
                r#"{"action":"remove","target":"acme/site@prod:ANTHROPIC_API_KEY","deleteSecret":true}"#
            ),
            [
                "ai",
                "ci",
                "remove",
                "acme/site@prod:ANTHROPIC_API_KEY",
                "--delete-secret",
                "--json"
            ]
        );
        assert_eq!(
            argv(r#"{"action":"remove","target":"acme/app"}"#),
            ["ai", "ci", "remove", "acme/app", "--json"]
        );
        assert_eq!(argv(r#"{"action":"sync"}"#), ["ai", "ci", "sync", "--json"]);
        assert_eq!(
            argv(r#"{"action":"sync","target":"acme/app:CLAUDE_CODE_OAUTH_TOKEN","force":true}"#),
            [
                "ai",
                "ci",
                "sync",
                "acme/app:CLAUDE_CODE_OAUTH_TOKEN",
                "--force",
                "--json"
            ]
        );
    }

    #[test]
    fn refuses_values_that_could_become_flags_or_other_words() {
        assert!(refused(r#"{"action":"add","repo":"--force"}"#));
        assert!(refused(r#"{"action":"add","repo":"acme"}"#));
        assert!(refused(r#"{"action":"add","repo":"acme/app extra"}"#));
        assert!(refused(r#"{"action":"add","repo":"acme/../etc"}"#));
        assert!(refused(r#"{"action":"add","repo":"acme/.."}"#));
        assert!(refused(
            r#"{"action":"add","repo":"acme/app","environment":"-x"}"#
        ));
        assert!(refused(
            r#"{"action":"add","repo":"acme/app","environment":"a;b"}"#
        ));
        assert!(refused(
            r#"{"action":"add","repo":"acme/app","secret":"1TOKEN"}"#
        ));
        assert!(refused(
            r#"{"action":"add","repo":"acme/app","secret":"MY-TOKEN"}"#
        ));
        assert!(refused(
            r#"{"action":"add","repo":"acme/app","account":"--json"}"#
        ));
        assert!(refused(
            r#"{"action":"add","repo":"acme/app","group":"-g"}"#
        ));
        assert!(refused(
            r#"{"action":"add","repo":"acme/app","group":"ci","account":"2"}"#
        ));
        assert!(refused(r#"{"action":"remove","target":"--delete-secret"}"#));
        assert!(refused(r#"{"action":"remove","target":""}"#));
        assert!(refused(r#"{"action":"sync","target":"-f"}"#));
        assert!(refused("{\"action\":\"remove\",\"target\":\"a\\nb\"}"));
        // No free-form argv and no other verb.
        assert!(serde_json::from_str::<CiAction>(r#"{"action":"run"}"#).is_err());
        assert!(serde_json::from_str::<CiAction>(r#"{"args":["ai","ci","status"]}"#).is_err());
    }

    #[test]
    fn a_failed_push_still_answers_with_its_results() {
        let doc = outcome(&out(1, SYNC, ""));
        assert_eq!(doc["results"][1]["result"], "failed");
        let doc = outcome(&out(0, STATUS, ""));
        assert!(is_status(&doc));
        assert!(has_targets(&doc));
        assert!(!has_targets(&json!({"targets": [], "accounts": []})));
    }

    #[test]
    fn a_failure_without_results_reads_as_ok_false() {
        let doc = outcome(&out(1, "", "Error: there is no setup-token account yet"));
        assert_eq!(doc["ok"], false);
        assert_eq!(doc["code"], "local");
        assert!(doc["message"].as_str().unwrap().contains("setup-token"));
        let doc = outcome(&out(
            1,
            r#"{"error":{"code":"validation","message":"acme/app:X is already kept"}}"#,
            "",
        ));
        assert_eq!(doc["code"], "validation");
        assert_eq!(doc["message"], "acme/app:X is already kept");
        let doc = outcome(&out(0, "not json", ""));
        assert_eq!(doc["ok"], false);
    }

    #[test]
    fn notifies_only_secrets_that_moved_to_another_account() {
        let sync: Value = serde_json::from_str(SYNC).unwrap();
        assert_eq!(
            notices(&sync),
            ["CI secret acme/app now uses b@example.com"]
        );
        let first = json!({"results": [
            {"target": "acme/app@prod:X", "result": "pushed", "account": "a@example.com", "previous": null},
            {"target": "acme/b:X", "result": "unchanged", "account": "a@example.com", "previous": "b@example.com"},
            {"target": "acme/c:X", "result": "would-push", "account": "a@example.com", "previous": "b@example.com"},
        ]});
        assert!(notices(&first).is_empty());
        let env = json!({"results": [
            {"target": "acme/site@prod:ANTHROPIC_API_KEY", "result": "pushed", "account": "b@example.com", "previous": "a@example.com"},
        ]});
        assert_eq!(
            notices(&env),
            ["CI secret acme/site@prod now uses b@example.com"]
        );
        assert!(notices(&json!({"results": []})).is_empty());
    }
}
