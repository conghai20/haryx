//! Codex's session logs ("rollouts"): `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<time>-<uuid>.jsonl`
//! and `archived_sessions/`. Each line is `{"timestamp", "type", "payload"}`
//! (`protocol/src/protocol.rs`, `history/src/rollout_payload.rs`); the lines read here:
//!
//! - `session_meta`: `id`, `cwd`, `creator_account_id`, `creator_user_id`;
//! - `turn_context`: `model`;
//! - `event_msg` with `payload.type == "token_count"`: `info.last_token_usage` and `rate_limits`.
//!
//! Compressed rollouts (`.jsonl.zst`, an off-by-default Codex feature) are skipped.

use std::path::{Path, PathBuf};

use serde_json::Value;

const DIRS: &[&str] = &["sessions", "archived_sessions"];
/// Deepest folder level walked under `sessions/` (`YYYY/MM/DD`), with room to spare.
const MAX_DEPTH: usize = 5;

/// Every plain rollout file under a `CODEX_HOME`.
pub fn files(codex_home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in DIRS {
        walk(&codex_home.join(dir), 0, &mut out);
    }
    out.sort();
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth < MAX_DEPTH {
            walk(&path, depth + 1, out);
        } else if kind.is_file() && is_rollout(&path) {
            out.push(path);
        }
    }
}

fn is_rollout(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("rollout-") && n.ends_with(".jsonl"))
}

/// Tokens of one reply, as `TokenUsage` names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub cached_input: u64,
    pub output: u64,
    pub reasoning: u64,
}

impl Usage {
    pub fn from_value(v: &Value) -> Option<Usage> {
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        v.is_object().then(|| Usage {
            input: n("input_tokens"),
            cached_input: n("cached_input_tokens"),
            output: n("output_tokens"),
            reasoning: n("reasoning_output_tokens"),
        })
    }

    pub fn total(&self) -> u64 {
        // `input_tokens` includes the cached part, and `output_tokens` the reasoning part.
        self.input + self.output
    }

    pub fn is_zero(&self) -> bool {
        self.total() == 0
    }
}

/// One parsed line.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Meta {
        id: String,
        cwd: Option<String>,
        account_id: Option<String>,
        user_id: Option<String>,
    },
    Model(String),
    TokenCount {
        at: Option<i64>,
        usage: Option<Usage>,
        /// `info.total_token_usage`: the session so far. Codex repeats a `token_count` with the
        /// same total (a rate-limit update alone), so history counts a reply only when it grows.
        total: Option<Usage>,
        rate_limits: Option<Value>,
    },
    Other,
}

/// A line, or `None` when it is not JSON.
pub fn parse_line(text: &str) -> Option<Line> {
    let v: Value = serde_json::from_str(text).ok()?;
    let payload = v.get("payload").unwrap_or(&Value::Null);
    let s = |p: &Value, k: &str| p.get(k).and_then(Value::as_str).map(str::to_owned);
    Some(match v.get("type").and_then(Value::as_str) {
        Some("session_meta") => {
            // Newer Codex nests the meta under `payload.meta`; older writes it flat.
            let meta = payload.get("meta").unwrap_or(payload);
            Line::Meta {
                id: s(meta, "id").unwrap_or_default(),
                cwd: s(meta, "cwd"),
                account_id: s(meta, "creator_account_id"),
                user_id: s(meta, "creator_user_id"),
            }
        }
        Some("turn_context") => match s(payload, "model") {
            Some(model) => Line::Model(model),
            None => Line::Other,
        },
        Some("event_msg") if s(payload, "type").as_deref() == Some("token_count") => {
            let usage = payload
                .get("info")
                .and_then(|i| i.get("last_token_usage"))
                .and_then(Usage::from_value);
            let total = payload
                .get("info")
                .and_then(|i| i.get("total_token_usage"))
                .and_then(Usage::from_value);
            let rate_limits = payload
                .get("rate_limits")
                .filter(|r| r.is_object())
                .cloned();
            Line::TokenCount {
                at: v
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .and_then(parse_time),
                usage,
                total,
                rate_limits,
            }
        }
        _ => Line::Other,
    })
}

/// RFC 3339 to unix seconds.
pub fn parse_time(text: &str) -> Option<i64> {
    text.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}

/// The file's modification time, unix seconds.
pub fn mtime(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let secs = modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    i64::try_from(secs).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Real field names, as Codex 0.x writes them.
    pub(crate) fn sample(account: &str, user: &str, used: f64) -> String {
        [
            format!(
                r#"{{"timestamp":"2026-12-05T10:00:00.000Z","type":"session_meta","payload":{{"id":"0199-sess","timestamp":"2026-12-05T10:00:00Z","cwd":"/work/app","originator":"codex_cli_rs","cli_version":"0.70.0","creator_account_id":"{account}","creator_user_id":"{user}"}}}}"#
            ),
            r#"{"timestamp":"2026-12-05T10:00:01.000Z","type":"turn_context","payload":{"cwd":"/work/app","approval_policy":"on-request","model":"gpt-5.5-codex","summary":"auto"}}"#.to_owned(),
            format!(
                r#"{{"timestamp":"2026-12-05T10:00:05.000Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":1200,"cached_input_tokens":200,"output_tokens":300,"reasoning_output_tokens":100,"total_tokens":1500}},"last_token_usage":{{"input_tokens":1200,"cached_input_tokens":200,"output_tokens":300,"reasoning_output_tokens":100,"total_tokens":1500}},"model_context_window":272000}},"rate_limits":{{"limit_id":"codex","primary":{{"used_percent":{used},"window_minutes":300,"resets_at":1796000000}},"secondary":{{"used_percent":12.0,"window_minutes":10080,"resets_at":1796500000}},"plan_type":"plus"}}}}}}"#
            ),
            r#"{"timestamp":"2026-12-05T10:00:06.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[]}}"#.to_owned(),
        ]
        .join("\n")
            + "\n"
    }

    #[test]
    fn parses_the_lines_it_needs() {
        let text = sample("acct-a", "user-a", 40.0);
        let lines: Vec<Line> = text.lines().filter_map(parse_line).collect();
        assert_eq!(
            lines[0],
            Line::Meta {
                id: "0199-sess".into(),
                cwd: Some("/work/app".into()),
                account_id: Some("acct-a".into()),
                user_id: Some("user-a".into()),
            }
        );
        assert_eq!(lines[1], Line::Model("gpt-5.5-codex".into()));
        let Line::TokenCount {
            at,
            usage,
            rate_limits,
            ..
        } = &lines[2]
        else {
            panic!("{:?}", lines[2])
        };
        assert_eq!(*at, Some(1_796_464_805));
        assert_eq!(
            *usage,
            Some(Usage {
                input: 1200,
                cached_input: 200,
                output: 300,
                reasoning: 100
            })
        );
        assert_eq!(
            rate_limits.as_ref().unwrap()["primary"]["used_percent"],
            40.0
        );
        assert_eq!(lines[3], Line::Other);
        assert_eq!(parse_line("not json"), None);
    }

    #[test]
    fn walks_sessions_and_archived_sessions_only() {
        let tmp = tempfile::TempDir::new().unwrap();
        let day = tmp.path().join("sessions/2026/12/05");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::create_dir_all(tmp.path().join("archived_sessions")).unwrap();
        std::fs::write(day.join("rollout-2026-12-05T10-00-00-x.jsonl"), "").unwrap();
        std::fs::write(day.join("rollout-z.jsonl.zst"), "").unwrap();
        std::fs::write(day.join("notes.jsonl"), "").unwrap();
        std::fs::write(tmp.path().join("archived_sessions/rollout-old.jsonl"), "").unwrap();
        std::fs::write(tmp.path().join("history.jsonl"), "").unwrap();
        assert_eq!(files(tmp.path()).len(), 2);
    }
}
