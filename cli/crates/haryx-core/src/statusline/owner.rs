//! Whose reading a statusline input carries.
//!
//! The input says nothing about the account behind its `rate_limits`: they come from the
//! session's last API response, and the bridge credits them to the login the config home holds
//! now. After a switch, an idle session keeps handing over the previous account's reading, which
//! would then be stored for the new one.
//!
//! A window's reset time is fixed until it passes, so a reading whose reset differs from a stored
//! window that has not reset yet is another account's ([`Owner::Other`]). When no stored window
//! can tell ([`Owner::Unknown`]: nothing stored, or every stored window past its reset), the
//! reading is trusted only when the session has answered since the last switch, a margin
//! ([`SWITCH_SETTLE_S`]) after it so a request still in flight on the old login does not count.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::{Map, Value};

use super::{SAME_WINDOW_S, WINDOWS, window};
use crate::oauth::parse_iso_epoch;

/// After a switch, how long a response may still come from a request sent on the old login.
pub const SWITCH_SETTLE_S: f64 = 300.0;

/// How much of the transcript's end is searched for the session's last response.
const TRANSCRIPT_TAIL_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// Every stored window still running has the reading's reset time.
    Same,
    /// A stored window still running has another reset time: another account's reading.
    Other,
    /// No stored window still running to compare with.
    Unknown,
}

/// Whose reading `fresh` is, compared with the account's `stored` one at `now` (epoch seconds).
pub fn owner(stored: Option<&Value>, fresh: &Map<String, Value>, now: f64) -> Owner {
    let fresh_value = Value::Object(fresh.clone());
    let mut verdict = Owner::Unknown;
    for key in WINDOWS {
        let Some((_, Some(kept))) = window(stored, key) else {
            continue;
        };
        if kept <= now {
            continue;
        }
        let Some((_, Some(got))) = window(Some(&fresh_value), key) else {
            continue;
        };
        if (got - kept).abs() > SAME_WINDOW_S {
            return Owner::Other;
        }
        verdict = Owner::Same;
    }
    verdict
}

/// Whether the session answered at least [`SWITCH_SETTLE_S`] after the account switch at
/// `switched_at`. No recorded switch counts as answered; an unreadable transcript does not.
pub fn answered_since(switched_at: Option<f64>, transcript: Option<&Path>) -> bool {
    let Some(switched_at) = switched_at else {
        return true;
    };
    transcript
        .and_then(last_response_at)
        .is_some_and(|at| at >= switched_at + SWITCH_SETTLE_S)
}

/// Epoch seconds of the last assistant message in a Claude Code transcript (JSON lines).
fn last_response_at(path: &Path) -> Option<f64> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(TRANSCRIPT_TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let text = String::from_utf8_lossy(&tail);
    text.lines().rev().find_map(|line| {
        let entry: Value = serde_json::from_str(line).ok()?;
        if entry.get("type").and_then(Value::as_str) != Some("assistant") {
            return None;
        }
        entry
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_iso_epoch)
    })
}
