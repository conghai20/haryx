//! The CLI's `--json` shapes the backend reads itself (the UI reads them too, in `src/lib/types.ts`).
//! Contracts: `packages/contracts/`. Unknown fields are ignored and every optional field may be absent,
//! so a newer CLI never breaks an older app.

use serde::{Deserialize, Serialize};

/// `haryx list --json`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountList {
    pub schema_version: i64,
    pub active_account_number: Option<i64>,
    pub accounts: Vec<Account>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub number: i64,
    pub email: String,
    pub organization_uuid: Option<String>,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub usage_status: String,
    pub usage: Option<Usage>,
    pub alias: Option<String>,
    pub disabled: Option<bool>,
    pub login_expires_at: Option<jiff::Timestamp>,
    pub plan: Option<Plan>,
}

impl Account {
    /// Stable across slot moves: accounts are identified by (email, org).
    pub fn identity_key(&self) -> String {
        format!(
            "{}|{}",
            self.email,
            self.organization_uuid.as_deref().unwrap_or("")
        )
    }

    pub fn display_name(&self) -> &str {
        self.alias
            .as_deref()
            .filter(|a| !a.is_empty())
            .unwrap_or(&self.email)
    }

    pub fn status_note(&self) -> Option<&'static str> {
        match self.usage_status.as_str() {
            "ok" => None,
            "token_expired" => Some("Token expired — refreshes automatically"),
            "api_key" => Some("API key (no quota)"),
            "relogin_required" => Some("Re-login needed: use Sign in again"),
            "foreign_credential" => Some("Credential belongs to another account"),
            "no_credentials" => Some("No stored credentials: use Sign in again"),
            _ => Some("Usage unavailable"),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub five_hour: Option<UsageWindow>,
    pub seven_day: Option<UsageWindow>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub pct: Option<f64>,
    pub resets_at: Option<jiff::Timestamp>,
    pub countdown: Option<String>,
    pub ahead_of_pace: Option<bool>,
    pub projected_exhaustion_at: Option<jiff::Timestamp>,
    pub will_last_to_reset: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Plan {
    pub label: Option<String>,
    pub expired: Option<bool>,
}

/// `haryx ai sessions --json`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct SessionList {
    pub sessions: Vec<Session>,
    #[serde(default)]
    pub unreadable: usize,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub pid: i64,
    pub account: Option<i64>,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub started_at: i64,
    pub status: Option<String>,
    /// What the session waits on the user for ("permission prompt", ...), from Claude Code's record.
    #[serde(default)]
    pub waiting_for: Option<String>,
}

/// One `mappings.json` entry: a folder whose plain `haryx run` uses this account.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mapping {
    pub path: String,
    pub email: String,
    pub organization_uuid: String,
}

/// `<store root>/mappings.json` (`{"mappings": {path: {email, organizationUuid, ...}}}`), sorted by
/// path, as macOS reads it. A missing or unreadable file means no mappings.
pub fn parse_mappings(text: &str) -> Vec<Mapping> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(table) = root.get("mappings").and_then(|m| m.as_object()) else {
        return Vec::new();
    };
    let field = |entry: &serde_json::Value, key: &str| {
        entry
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let mut out: Vec<Mapping> = table
        .iter()
        .map(|(path, entry)| Mapping {
            path: path.clone(),
            email: field(entry, "email"),
            organization_uuid: field(entry, "organizationUuid"),
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// `haryx ai --provider codex list --json` (`packages/contracts/haryx/accounts-codex.json`).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexList {
    pub active: Option<i64>,
    #[serde(default)]
    pub accounts: Vec<CodexAccount>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexAccount {
    pub num: i64,
    pub alias: Option<String>,
    #[serde(default)]
    pub active: bool,
    /// `chatgpt` or `api_key`.
    #[serde(default)]
    pub credential: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub key_hint: Option<String>,
    #[serde(default = "signed_in_default")]
    pub signed_in: bool,
    pub usage: Option<CodexUsage>,
}

fn signed_in_default() -> bool {
    true
}

impl CodexAccount {
    /// Stable across slot moves: the sign-in's email, else (API keys) the key's last characters.
    pub fn identity_key(&self) -> String {
        match (&self.email, &self.key_hint) {
            (Some(email), _) if !email.is_empty() => email.clone(),
            (_, Some(hint)) => format!("key-{hint}"),
            _ => format!("slot-{}", self.num),
        }
    }

    /// The alias, else the email, else "Account N" (the cards' title).
    pub fn display_name(&self) -> String {
        self.alias
            .as_deref()
            .filter(|a| !a.is_empty())
            .or(self.email.as_deref().filter(|e| !e.is_empty()))
            .map_or_else(|| format!("Account {}", self.num), str::to_owned)
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexUsage {
    pub five_hour: Option<CodexWindow>,
    pub seven_day: Option<CodexWindow>,
}

/// One limit window: `utilization` is percent used; the forecast fields come from the CLI's pace.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexWindow {
    pub utilization: Option<f64>,
    pub resets_at: Option<jiff::Timestamp>,
    pub expected_pct: Option<f64>,
    pub projected_exhaustion_at: Option<jiff::Timestamp>,
    pub will_last_to_reset: Option<bool>,
}

/// `haryx ai --provider codex repair --json`'s `repair` object.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct CodexRepair {
    pub result: String,
    pub intruder: Option<i64>,
    pub active: Option<i64>,
    pub email: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTRACTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../packages/contracts");

    fn fixture(rel: &str) -> String {
        std::fs::read_to_string(format!("{CONTRACTS}/{rel}")).unwrap()
    }

    #[test]
    fn decodes_the_cswap_list_contract() {
        let list: AccountList = serde_json::from_str(&fixture("cswap/list.json")).unwrap();
        assert_eq!(list.active_account_number, Some(3));
        let active = list.accounts.iter().find(|a| a.active).unwrap();
        assert_eq!(active.display_name(), "work");
        let five = active.usage.as_ref().unwrap().five_hour.as_ref().unwrap();
        assert_eq!(five.pct, Some(88.0));
        assert!(five.resets_at.is_some(), "microsecond offsets parse");
        let relogin = list.accounts.iter().find(|a| a.number == 4).unwrap();
        assert_eq!(relogin.disabled, Some(true));
        assert_eq!(
            relogin.status_note(),
            Some("Re-login needed: use Sign in again")
        );
    }

    #[test]
    fn decodes_the_haryx_list_contract() {
        let list: AccountList =
            serde_json::from_str(&fixture("haryx/list-unavailable.json")).unwrap();
        assert!(!list.accounts.is_empty());
        assert!(list.accounts.iter().all(|a| a.usage.is_none()));
    }

    #[test]
    fn decodes_the_sessions_contract() {
        let list: SessionList = serde_json::from_str(&fixture("haryx/sessions.json")).unwrap();
        assert_eq!(list.sessions.len(), 2);
        assert_eq!(list.sessions[0].account, Some(1));
        assert_eq!(list.sessions[1].status, None);
    }

    #[test]
    fn identity_survives_slot_moves() {
        let a: Account =
            serde_json::from_str(r#"{"number":1,"email":"a@x.com","organizationUuid":"o"}"#)
                .unwrap();
        let mut b = a.clone();
        b.number = 7;
        assert_eq!(a.identity_key(), b.identity_key());
        assert_eq!(a.identity_key(), "a@x.com|o");
    }

    #[test]
    fn mappings_are_read_sorted_and_tolerate_junk() {
        let text = r#"{"schemaVersion":1,"mappings":{
            "D:\\work\\b":{"email":"b@x.com","organizationUuid":"o","added":"2026"},
            "C:\\code\\a":{"email":"a@x.com"}}}"#;
        let m = parse_mappings(text);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].path, r"C:\code\a");
        assert_eq!(m[0].organization_uuid, "");
        assert_eq!(m[1].email, "b@x.com");
        assert!(parse_mappings("{not json").is_empty());
        assert!(parse_mappings(r#"{"mappings":[]}"#).is_empty());
    }

    #[test]
    fn codex_list_reads_the_contract_fixture() {
        let text = include_str!("../../../../packages/contracts/haryx/accounts-codex.json");
        let list: CodexList = serde_json::from_str(text).unwrap();
        assert_eq!(list.active, Some(1));
        let home = &list.accounts[0];
        assert_eq!(home.display_name(), "home");
        assert_eq!(home.identity_key(), "alice@example.com");
        let five = home.usage.as_ref().unwrap().five_hour.as_ref().unwrap();
        assert_eq!(five.utilization, Some(40.0));
        assert_eq!(five.will_last_to_reset, Some(true));
        let key = &list.accounts[1];
        assert_eq!(key.credential, "api_key");
        assert_eq!(key.identity_key(), "key-abcd");
        assert_eq!(key.display_name(), "Account 2");
        assert!(key.usage.is_none());
    }

    #[test]
    fn codex_account_defaults_to_signed_in_when_the_field_is_missing() {
        let a: CodexAccount = serde_json::from_str(r#"{"num":3}"#).unwrap();
        assert!(a.signed_in);
        assert_eq!(a.identity_key(), "slot-3");
    }
}
