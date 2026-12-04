//! Token usage from Gemini CLI's own session files, as rows for the shared usage report.
//!
//! Sessions live at `<home>/.gemini/tmp/<project>/chats/session-*.jsonl` (one record per line;
//! a reply is appended again once its token counts arrive, so the last copy of an id wins), with
//! subagents one folder deeper, and `session-*.json` (one object) from releases before 2026-04.
//! `<project>` is a slug that `<home>/.gemini/projects.json` maps back to the folder.
//!
//! Sessions in an account's own home belong to it. Sessions in the default home belong to the
//! account that was active when they started ([`super::GeminiStore::switches`]), and are marked
//! approximate, since `gemini` may have read another key from a project `.env`.
//!
//! ponytail: every report re-reads the session files; an index like Claude's when that is slow.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{GeminiStore, home};
use crate::usage_history::Tokens;
use crate::usage_history::report::Row;

/// Every reply since `since` (unix seconds), across the account homes and the default home.
pub fn rows(store: &GeminiStore, since: i64) -> Vec<Row> {
    let mut out = Vec::new();
    if let Ok((accounts, _)) = store.list() {
        for account in &accounts {
            let dir = home::account_home(store.root(), account.num).join(".gemini");
            out.extend(read_home(&dir, since, |_| (Some(account.num), false)));
        }
    }
    let switches = store.switches();
    out.extend(read_home(&store.default_gemini_dir(), since, |started| {
        (active_at(&switches, started), true)
    }));
    out
}

/// The account active at `at`: the last switch at or before it.
fn active_at(switches: &[(i64, i64)], at: i64) -> Option<i64> {
    switches
        .iter()
        .take_while(|(when, _)| *when <= at)
        .last()
        .map(|(_, num)| *num)
}

/// The replies under one `.gemini` directory. `owner` gives a session's account and whether that
/// guess is approximate, from the session's start time.
fn read_home(dot: &Path, since: i64, owner: impl Fn(i64) -> (Option<i64>, bool)) -> Vec<Row> {
    let projects = project_names(dot);
    let Ok(entries) = std::fs::read_dir(dot.join("tmp")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let slug = entry.file_name().to_string_lossy().into_owned();
        let project = projects.get(&slug).cloned().unwrap_or(slug);
        for file in session_files(&entry.path().join("chats")) {
            if modified_before(&file, since) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let session = parse_session(&text);
            let Some(started) = session.replies.first().map(|r| r.at) else {
                continue;
            };
            let (account, approximate) = owner(started);
            out.extend(
                session
                    .replies
                    .into_iter()
                    .filter(|r| r.at >= since)
                    .map(|r| Row {
                        hour: r.at - r.at.rem_euclid(3600),
                        account,
                        approximate,
                        project: project.clone(),
                        session: session.id.clone(),
                        model: r.model,
                        replies: 1,
                        tokens: r.tokens,
                    }),
            );
        }
    }
    out
}

/// `projects.json` reversed: slug to folder.
fn project_names(dot: &Path) -> HashMap<String, String> {
    let text = std::fs::read_to_string(dot.join("projects.json")).unwrap_or_default();
    let data: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    data.get("projects")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(path, slug)| Some((slug.as_str()?.to_owned(), path.clone())))
                .collect()
        })
        .unwrap_or_default()
}

/// `session-*.json(l)` in `chats`, and the subagent `.jsonl` files one folder down.
fn session_files(chats: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(chats) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if let Ok(sub) = std::fs::read_dir(&path) {
                out.extend(
                    sub.flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|e| e == "jsonl")),
                );
            }
        } else if name.starts_with("session-")
            && (name.ends_with(".jsonl") || name.ends_with(".json"))
        {
            out.push(path);
        }
    }
    out
}

fn modified_before(file: &Path, since: i64) -> bool {
    let modified = std::fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    modified.is_some_and(|m| m < since)
}

#[derive(Debug, Default, PartialEq)]
struct Session {
    id: String,
    replies: Vec<Reply>,
}

#[derive(Debug, Clone, PartialEq)]
struct Reply {
    at: i64,
    model: String,
    tokens: Tokens,
}

/// One session file, either format. Unreadable lines are skipped.
fn parse_session(text: &str) -> Session {
    if let Ok(Value::Object(whole)) = serde_json::from_str::<Value>(text) {
        let id = str_of(whole.get("sessionId"));
        let messages = whole.get("messages").and_then(Value::as_array);
        return Session {
            id,
            replies: dedupe(messages.into_iter().flatten()),
        };
    }
    let records: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let id = records
        .iter()
        .find_map(|r| r.get("sessionId").and_then(Value::as_str))
        .unwrap_or_default()
        .to_owned();
    Session {
        id,
        replies: dedupe(records.iter()),
    }
}

/// The replies with token counts, the last copy of each id, oldest first.
fn dedupe<'a>(records: impl Iterator<Item = &'a Value>) -> Vec<Reply> {
    let mut by_id: BTreeMap<String, Reply> = BTreeMap::new();
    for (i, record) in records.enumerate() {
        if record.get("type").and_then(Value::as_str) != Some("gemini") {
            continue;
        }
        let Some(reply) = reply(record) else {
            continue;
        };
        let id = record
            .get("id")
            .and_then(Value::as_str)
            .map_or_else(|| format!("#{i}"), str::to_owned);
        by_id.insert(id, reply);
    }
    let mut replies: Vec<Reply> = by_id.into_values().collect();
    replies.sort_by_key(|r| r.at);
    replies
}

/// A reply's time, model and tokens. `input` already counts `cached`, and `output` leaves out
/// `thoughts`, which are billed as output; tool-use prompt tokens are billed as input.
fn reply(record: &Value) -> Option<Reply> {
    let tokens = record.get("tokens").filter(|t| t.is_object())?;
    let n = |k: &str| tokens.get(k).and_then(Value::as_u64).unwrap_or(0);
    let at = record
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(|t| t.parse::<jiff::Timestamp>().ok())?
        .as_second();
    let cached = n("cached");
    Some(Reply {
        at,
        model: str_of(record.get("model")),
        tokens: Tokens {
            input: n("input").saturating_sub(cached) + n("tool"),
            output: n("output") + n("thoughts"),
            cache_read: cached,
            ..Tokens::default()
        },
    })
}

fn str_of(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSONL: &str = concat!(
        r#"{"sessionId":"s1","projectHash":"p","startTime":"2026-12-01T10:00:00Z"}"#,
        "\n",
        r#"{"id":"u1","timestamp":"2026-12-01T10:00:01Z","type":"user","content":"hi"}"#,
        "\n",
        r#"{"id":"g1","timestamp":"2026-12-01T10:00:05Z","type":"gemini","content":"","model":"gemini-4-neon"}"#,
        "\n",
        r#"{"id":"g1","timestamp":"2026-12-01T10:00:05Z","type":"gemini","content":"","model":"gemini-4-neon","tokens":{"input":100,"output":20,"cached":40,"thoughts":5,"tool":3,"total":128}}"#,
        "\n",
        "not json\n",
        r#"{"$rewindTo":"u1"}"#,
        "\n",
        r#"{"id":"g2","timestamp":"2026-12-01T11:30:00Z","type":"gemini","content":"","model":"gemini-3.8-flash","tokens":{"input":10,"output":1,"cached":0,"total":11}}"#,
        "\n",
    );

    #[test]
    fn last_copy_wins_and_tokens_map_to_billing_kinds() {
        let s = parse_session(JSONL);
        assert_eq!(s.id, "s1");
        assert_eq!(s.replies.len(), 2);
        let first = &s.replies[0];
        assert_eq!(first.model, "gemini-4-neon");
        assert_eq!(
            (
                first.tokens.input,
                first.tokens.cache_read,
                first.tokens.output
            ),
            (63, 40, 25)
        );
    }

    #[test]
    fn reads_the_legacy_single_object_format() {
        let legacy = r#"{"sessionId":"old","messages":[
            {"id":"a","timestamp":"2026-03-01T00:00:00Z","type":"gemini","model":"gemini-2.5-flash-lite","tokens":{"input":5,"output":5,"cached":0,"total":10}},
            {"id":"b","timestamp":"2026-03-01T00:01:00Z","type":"user"}]}"#;
        let s = parse_session(legacy);
        assert_eq!((s.id.as_str(), s.replies.len()), ("old", 1));
    }

    #[test]
    fn the_active_account_is_the_last_switch_before_the_session() {
        let switches = [(100, 1), (200, 2)];
        assert_eq!(active_at(&switches, 50), None);
        assert_eq!(active_at(&switches, 150), Some(1));
        assert_eq!(active_at(&switches, 200), Some(2));
    }

    #[test]
    fn reads_a_home_with_projects_and_subagents() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dot = tmp.path().join(".gemini");
        let chats = dot.join("tmp").join("my-app").join("chats");
        std::fs::create_dir_all(chats.join("s1")).unwrap();
        std::fs::write(chats.join("session-2026-12-01T10-00-s1.jsonl"), JSONL).unwrap();
        std::fs::write(chats.join("s1").join("sub.jsonl"), JSONL).unwrap();
        std::fs::write(chats.join("notes.txt"), "x").unwrap();
        std::fs::write(
            dot.join("projects.json"),
            r#"{"projects":{"/Users/me/my-app":"my-app"}}"#,
        )
        .unwrap();
        let rows = read_home(&dot, 0, |_| (Some(7), false));
        assert_eq!(rows.len(), 4, "two replies in each of two files");
        assert!(
            rows.iter()
                .all(|r| r.project == "/Users/me/my-app" && r.account == Some(7))
        );
        assert_eq!(rows[0].hour % 3600, 0);
        let late = read_home(&dot, 1_797_000_000, |_| (None, true));
        assert!(late.is_empty(), "replies before `since` are left out");
    }
}
