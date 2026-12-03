//! Teams (`haryx team …`): the Team pane and the account card's Share action. The UI never sends
//! arguments: it names one [`TeamAction`] with typed values, each value is checked here, and the
//! argv is built from fixed words. Nothing the user typed can become a flag or another command.
//!
//! The answer is the CLI's JSON object, or `{"ok": false, "code", "message"}` (as `sync`), so the UI
//! can turn the code into plain words (`src/lib/team.ts`).

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::cli::{DEFAULT_TIMEOUT, Output};
use crate::state::AppState;

/// After a change to who holds what: soon, so shares reach (or leave) this PC's slots.
const SYNC_AFTER: Duration = Duration::from_secs(1);
/// Team names and member labels, as the server keeps them.
const MAX_NAME: usize = 64;
const MAX_EMAIL: usize = 254;
/// A join code or a whole `https://haryx.wecoap.com/platform/join/…` link.
const MAX_CODE: usize = 512;
const MAX_ID: usize = 64;

/// One `haryx team` command the UI may run. Ids come from the CLI's own JSON (`team list|show`).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum TeamAction {
    List,
    Show {
        team: String,
    },
    Create {
        name: String,
        label: String,
    },
    /// By link (no email) or by email.
    Invite {
        team: String,
        email: Option<String>,
    },
    RevokeInvite {
        team: String,
        invite: String,
    },
    /// A code, a join link, or the id of an email invite.
    Join {
        code: String,
        label: String,
    },
    Approve {
        team: String,
        member: String,
    },
    Remove {
        team: String,
        member: String,
    },
    Role {
        team: String,
        member: String,
        admin: bool,
    },
    Leave {
        team: String,
    },
    Rename {
        team: String,
        name: String,
    },
    Delete {
        team: String,
    },
    /// No `to` shares with everyone, including members who join later.
    Share {
        team: String,
        account: String,
        #[serde(default)]
        to: Vec<String>,
        #[serde(default, rename = "acceptRisk")]
        accept_risk: bool,
    },
    Unshare {
        team: String,
        account: String,
        from: Option<String>,
    },
    Rotate {
        team: String,
        account: String,
    },
}

impl TeamAction {
    /// The argv after `haryx`, or why a value was refused.
    pub fn argv(&self) -> Result<Vec<String>, String> {
        let mut a: Vec<String> = vec!["team".into()];
        let mut push = |words: &[&str]| a.extend(words.iter().map(|w| (*w).to_string()));
        match self {
            TeamAction::List => push(&["list"]),
            TeamAction::Show { team } => push(&["show", "--team", id(team)?]),
            TeamAction::Create { name, label } => {
                push(&["create", text(name)?, "--label", text(label)?])
            }
            TeamAction::Invite { team, email } => {
                push(&["invite", "--team", id(team)?]);
                if let Some(e) = email {
                    push(&["--email", address(e)?]);
                }
            }
            TeamAction::RevokeInvite { team, invite } => {
                push(&["revoke", id(invite)?, "--team", id(team)?])
            }
            TeamAction::Join { code: c, label } => {
                push(&["join", code(c)?, "--label", text(label)?])
            }
            TeamAction::Approve { team, member } => {
                push(&["approve", id(member)?, "--team", id(team)?])
            }
            TeamAction::Remove { team, member } => {
                push(&["remove", id(member)?, "--team", id(team)?])
            }
            TeamAction::Role {
                team,
                member,
                admin,
            } => push(&[
                "role",
                id(member)?,
                if *admin { "admin" } else { "member" },
                "--team",
                id(team)?,
            ]),
            TeamAction::Leave { team } => push(&["leave", "--team", id(team)?]),
            TeamAction::Rename { team, name } => {
                push(&["rename", text(name)?, "--team", id(team)?])
            }
            TeamAction::Delete { team } => push(&["delete", "--team", id(team)?]),
            TeamAction::Share {
                team,
                account: acct,
                to,
                accept_risk,
            } => {
                push(&["share", account(acct)?, "--team", id(team)?]);
                for member in to {
                    push(&["--to", id(member)?]);
                }
                if *accept_risk {
                    push(&["--accept-risk"]);
                }
            }
            TeamAction::Unshare {
                team,
                account: acct,
                from,
            } => {
                push(&["unshare", account(acct)?, "--team", id(team)?]);
                if let Some(member) = from {
                    push(&["--from", id(member)?]);
                }
            }
            TeamAction::Rotate {
                team,
                account: acct,
            } => push(&["rotate", account(acct)?, "--team", id(team)?]),
        }
        a.push("--json".into());
        Ok(a)
    }

    /// Whether the command changes what a member holds, so a sync should follow it.
    fn moves_shares(&self) -> bool {
        !matches!(
            self,
            TeamAction::List
                | TeamAction::Show { .. }
                | TeamAction::Invite { .. }
                | TeamAction::RevokeInvite { .. }
                | TeamAction::Rename { .. }
        )
    }
}

/// A team, member or invite id: a UUID (or a prefix of one), as the CLI printed it.
fn id(value: &str) -> Result<&str, String> {
    let ok = !value.is_empty()
        && value.len() <= MAX_ID
        && !value.starts_with('-')
        && value.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    ok.then_some(value).ok_or_else(|| "Not a valid id.".into())
}

/// A team name or member label the user typed.
fn text(value: &str) -> Result<&str, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Enter a name.".into());
    }
    if value.chars().count() > MAX_NAME {
        return Err(format!("Use at most {MAX_NAME} characters."));
    }
    if value.starts_with('-') || value.chars().any(char::is_control) {
        return Err("Names can't start with - or hold control characters.".into());
    }
    Ok(value)
}

fn address(value: &str) -> Result<&str, String> {
    let value = value.trim();
    let ok = value.len() <= MAX_EMAIL
        && !value.starts_with('-')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
        && value.split_once('@').is_some_and(|(user, host)| {
            !user.is_empty() && host.contains('.') && !host.contains('@')
        });
    ok.then_some(value)
        .ok_or_else(|| "Enter an email address.".into())
}

/// A join code or link: printable ASCII without spaces.
fn code(value: &str) -> Result<&str, String> {
    let value = value.trim();
    let ok = !value.is_empty()
        && value.len() <= MAX_CODE
        && !value.starts_with('-')
        && value.chars().all(|c| c.is_ascii_graphic());
    ok.then_some(value)
        .ok_or_else(|| "Paste the invite code or link.".into())
}

/// An account as other commands take it: its slot number or its email.
fn account(value: &str) -> Result<&str, String> {
    let value = value.trim();
    if !value.is_empty() && value.len() <= 4 && value.chars().all(|c| c.is_ascii_digit()) {
        return Ok(value);
    }
    address(value).map_err(|_| "Not a valid account.".into())
}

fn failure(code: &str, message: &str) -> Value {
    serde_json::json!({ "ok": false, "code": code, "message": message })
}

/// The CLI's answer as the UI reads it: its JSON object on success; on failure always
/// `{"ok": false, "code", "message"}`, whether the CLI printed that, a `{"error": {code, message}}`
/// envelope, or only words on stderr.
pub fn outcome(out: &Output) -> Value {
    let parsed = serde_json::from_str::<Value>(out.stdout.trim())
        .ok()
        .filter(Value::is_object);
    let Some(value) = parsed else {
        return if out.success() {
            failure("local", "haryx printed no answer.")
        } else {
            failure("local", &out.error_message())
        };
    };
    if value.get("ok").and_then(Value::as_bool) == Some(false) {
        return value;
    }
    if let Some(error) = value.get("error").filter(|e| !e.is_null()) {
        let code = error.get("code").and_then(Value::as_str).unwrap_or("local");
        return failure(code, &out.error_message());
    }
    if out.success() {
        value
    } else {
        failure("local", &out.error_message())
    }
}

/// Run one team command. Refused values come back as `invalid`, never reach the CLI.
#[tauri::command]
pub async fn team(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: TeamAction,
) -> Result<Value, String> {
    let argv = match action.argv() {
        Ok(argv) => argv,
        Err(message) => return Ok(failure("invalid", &message)),
    };
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let cli = match state.cli() {
            Ok(cli) => cli,
            Err(e) => return failure("local", &e),
        };
        let args: Vec<&str> = argv.iter().map(String::as_str).collect();
        let result = match cli.run(&args, None, &[], DEFAULT_TIMEOUT) {
            Ok(out) => outcome(&out),
            Err(e) => failure("local", &e.to_string()),
        };
        let ok = result.get("ok").and_then(Value::as_bool) != Some(false);
        if ok && action.moves_shares() {
            state.refresh_soon();
            crate::sync::request(&app, SYNC_AFTER);
        }
        result
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEAM: &str = "7b1e2c44-9d0a-4f61-8c3e-2a5b6d7e8f90";
    const MEMBER: &str = "0d5e8f8e-1111-4c2b-8a57-0b7d1d6f9e22";

    fn parse(json: &str) -> TeamAction {
        serde_json::from_str(json).unwrap()
    }

    fn argv(json: &str) -> Vec<String> {
        parse(json).argv().unwrap()
    }

    #[test]
    fn builds_each_command_from_fixed_words() {
        assert_eq!(argv(r#"{"action":"list"}"#), ["team", "list", "--json"]);
        assert_eq!(
            argv(&format!(r#"{{"action":"show","team":"{TEAM}"}}"#)),
            ["team", "show", "--team", TEAM, "--json"]
        );
        assert_eq!(
            argv(r#"{"action":"create","name":" Studio ","label":"Hai"}"#),
            ["team", "create", "Studio", "--label", "Hai", "--json"]
        );
        assert_eq!(
            argv(&format!(
                r#"{{"action":"invite","team":"{TEAM}","email":"an@example.com"}}"#
            )),
            [
                "team",
                "invite",
                "--team",
                TEAM,
                "--email",
                "an@example.com",
                "--json"
            ]
        );
        assert_eq!(
            argv(&format!(
                r#"{{"action":"invite","team":"{TEAM}","email":null}}"#
            )),
            ["team", "invite", "--team", TEAM, "--json"]
        );
        assert_eq!(
            argv(
                r#"{"action":"join","code":"https://haryx.wecoap.com/platform/join/AB12-CD34","label":"Minh"}"#
            ),
            [
                "team",
                "join",
                "https://haryx.wecoap.com/platform/join/AB12-CD34",
                "--label",
                "Minh",
                "--json"
            ]
        );
        assert_eq!(
            argv(&format!(
                r#"{{"action":"role","team":"{TEAM}","member":"{MEMBER}","admin":true}}"#
            )),
            ["team", "role", MEMBER, "admin", "--team", TEAM, "--json"]
        );
        assert_eq!(
            argv(&format!(
                r#"{{"action":"share","team":"{TEAM}","account":"3","to":["{MEMBER}"],"acceptRisk":true}}"#
            )),
            [
                "team",
                "share",
                "3",
                "--team",
                TEAM,
                "--to",
                MEMBER,
                "--accept-risk",
                "--json"
            ]
        );
        assert_eq!(
            argv(&format!(
                r#"{{"action":"share","team":"{TEAM}","account":"3"}}"#
            )),
            ["team", "share", "3", "--team", TEAM, "--json"]
        );
        assert_eq!(
            argv(&format!(
                r#"{{"action":"unshare","team":"{TEAM}","account":"team@example.com","from":null}}"#
            )),
            [
                "team",
                "unshare",
                "team@example.com",
                "--team",
                TEAM,
                "--json"
            ]
        );
        assert_eq!(
            argv(&format!(
                r#"{{"action":"rotate","team":"{TEAM}","account":"team@example.com"}}"#
            )),
            [
                "team",
                "rotate",
                "team@example.com",
                "--team",
                TEAM,
                "--json"
            ]
        );
    }

    #[test]
    fn refuses_values_that_could_become_flags_or_other_words() {
        for json in [
            r#"{"action":"show","team":"--help"}"#.to_string(),
            r#"{"action":"show","team":"Studio; rm"}"#.to_string(),
            r#"{"action":"create","name":"--team","label":"Hai"}"#.to_string(),
            r#"{"action":"create","name":"","label":"Hai"}"#.to_string(),
            r#"{"action":"create","name":"a\nb","label":"Hai"}"#.to_string(),
            format!(
                r#"{{"action":"create","name":"{}","label":"Hai"}}"#,
                "x".repeat(65)
            ),
            r#"{"action":"join","code":"-x","label":"Hai"}"#.to_string(),
            r#"{"action":"join","code":"a b","label":"Hai"}"#.to_string(),
            format!(r#"{{"action":"invite","team":"{TEAM}","email":"not an email"}}"#),
            format!(r#"{{"action":"invite","team":"{TEAM}","email":"--x@y.z"}}"#),
            format!(r#"{{"action":"share","team":"{TEAM}","account":"--all"}}"#),
            format!(r#"{{"action":"share","team":"{TEAM}","account":"3","to":["Minh"]}}"#),
            format!(r#"{{"action":"approve","team":"{TEAM}","member":"-1"}}"#),
        ] {
            assert!(parse(&json).argv().is_err(), "{json}");
        }
    }

    #[test]
    fn unknown_actions_and_extra_arguments_do_not_parse() {
        assert!(serde_json::from_str::<TeamAction>(r#"{"action":"run"}"#).is_err());
        assert!(serde_json::from_str::<TeamAction>(r#"{"args":["team","list"]}"#).is_err());
    }

    fn out(status: i32, stdout: &str, stderr: &str) -> Output {
        Output {
            status,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    #[test]
    fn failures_always_carry_a_code_and_message() {
        const LIST: &str = include_str!("../../../../packages/contracts/haryx/team-list.json");
        let ok = outcome(&out(0, LIST, ""));
        assert_eq!(ok["teams"][0]["name"], "Studio");

        let flat = outcome(&out(
            1,
            r#"{"ok":false,"code":"not_admin","message":"no"}"#,
            "",
        ));
        assert_eq!(flat["code"], "not_admin");

        let envelope = outcome(&out(
            1,
            r#"{"error":{"code":"sync_locked","message":"Sync is locked"}}"#,
            "",
        ));
        assert_eq!(envelope["ok"], false);
        assert_eq!(envelope["code"], "sync_locked");
        assert_eq!(envelope["message"], "Sync is locked");

        let words = outcome(&out(2, "", "Error: unknown command team"));
        assert_eq!(words["code"], "local");
        assert_eq!(words["message"], "Error: unknown command team");
    }

    #[test]
    fn only_share_changes_trigger_a_sync() {
        assert!(!parse(r#"{"action":"list"}"#).moves_shares());
        assert!(parse(&format!(r#"{{"action":"leave","team":"{TEAM}"}}"#)).moves_shares());
    }
}
