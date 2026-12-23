//! What this machine contributes to sync, and how merged values come back to it.
//!
//! - `settings`: the `haryx config` keys this machine has set, except [`LOCAL_ONLY_SETTINGS`].
//! - `app-prefs`: `<store>/sync/app-prefs.json`, an object the macOS and Windows apps own (shared
//!   keys, plus `macos.*` / `windows.*` ones only that platform reads). The CLI does not interpret it.
//! - `account`: per Claude account, its user-set fields (alias, disabled, threshold, priority) with
//!   its email and organization. Never a token, never usage.
//! - `credential`: per API-key or setup-token account, the key or token itself. These never renew,
//!   so every machine can hold the same one. A browser login is never a credential row.
//!
//! "Changed at" for a local side is the modification time of the file it lives in.

use std::path::Path;

use serde_json::{Map, Value};

use super::SyncError;
use super::merge::Values;
use crate::credentials::looks_like_api_key;
use crate::settings::{
    LOCAL_ONLY_SETTINGS, SETTING_SPECS, set_setting, settings_path, unset_setting,
};
use crate::switcher::shared::SHARED_FIELD;
use crate::switcher::{SIGNED_IN_AT, Switcher, TOKEN_SET_AT};

pub const APP_PREFS_FILE: &str = "app-prefs.json";

/// Unix seconds of `path`'s last change; 0 when it does not exist.
pub fn mtime(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn local(err: impl std::fmt::Display) -> SyncError {
    SyncError::Local(err.to_string())
}

// --- settings ---------------------------------------------------------------------------------

fn syncable_keys() -> impl Iterator<Item = String> {
    SETTING_SPECS
        .iter()
        .map(|s| s.dotted())
        .filter(|k| !LOCAL_ONLY_SETTINGS.contains(&k.as_str()))
}

/// The syncable settings this machine has set, as `section.key` → JSON value.
pub fn read_settings(root: &Path) -> Result<(Values, i64), SyncError> {
    let path = settings_path(root);
    let raw: Map<String, Value> = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            local(format!(
                "{} is not valid JSON ({e}); fix it before syncing",
                path.display()
            ))
        })?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(err) => return Err(local(err)),
    };
    let values = syncable_keys()
        .filter_map(|dotted| {
            let (section, key) = dotted.split_once('.')?;
            let value = raw.get(section)?.get(key)?.clone();
            (!value.is_null()).then_some((dotted, value))
        })
        .collect();
    Ok((values, mtime(&path)))
}

/// Apply the merge to this machine's settings: each key `wanted` changes from `read` (what the
/// merge started from) is set or unset. A key changed in settings.json since `read`, such as by a
/// `config set` while the sync talked to the server, is left as it is now. Values this version
/// cannot take are skipped and named.
pub fn write_settings(
    root: &Path,
    read: &Values,
    wanted: &Values,
) -> Result<Vec<(String, String)>, SyncError> {
    let mut skipped = Vec::new();
    for dotted in syncable_keys() {
        match (read.get(&dotted), wanted.get(&dotted)) {
            (a, b) if a == b => {}
            (_, Some(value)) => {
                let raw = match value {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                if let Err(err) = set_setting(root, &dotted, &raw) {
                    skipped.push((dotted.clone(), err.to_string()));
                }
            }
            (Some(_), None) => {
                unset_setting(root, &dotted).map_err(local)?;
            }
            (None, None) => {}
        }
    }
    Ok(skipped)
}

// --- app preferences --------------------------------------------------------------------------

pub fn app_prefs_path(root: &Path) -> std::path::PathBuf {
    root.join("sync").join(APP_PREFS_FILE)
}

pub fn read_app_prefs(root: &Path) -> Result<(Values, i64), SyncError> {
    let path = app_prefs_path(root);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let values: Values = serde_json::from_str(&text)
                .map_err(|e| local(format!("{} is not a JSON object: {e}", path.display())))?;
            Ok((values, mtime(&path)))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok((Values::new(), 0)),
        Err(err) => Err(local(err)),
    }
}

/// Apply the merge to the app preferences: the keys `wanted` changes from `read`, on top of the
/// file as it is now (a preference the app saved during the sync stays).
pub fn write_app_prefs(root: &Path, read: &Values, wanted: &Values) -> Result<(), SyncError> {
    let (mut values, _) = read_app_prefs(root)?;
    for key in read.keys().chain(wanted.keys()) {
        match (read.get(key), wanted.get(key)) {
            (a, b) if a == b => {}
            (_, Some(v)) => {
                values.insert(key.clone(), v.clone());
            }
            (Some(_), None) => {
                values.remove(key);
            }
            (None, None) => {}
        }
    }
    let text = serde_json::to_string_pretty(&values).map_err(local)?;
    crate::account::vault::write_private(&root.join("sync"), APP_PREFS_FILE, &text)
        .map_err(SyncError::Account)
}

// --- accounts and credentials -----------------------------------------------------------------

/// One Claude account on this machine.
#[derive(Debug, Clone)]
pub struct LocalAccount {
    pub num: String,
    pub email: String,
    pub organization_uuid: String,
    pub organization_name: String,
    pub settings: Map<String, Value>,
    /// When this machine last stored the account's token ([`TOKEN_SET_AT`]); 0 when unknown.
    pub token_set_at: i64,
    /// When the user last added or signed in to the account here (Unix seconds); 0 when unknown.
    pub added_at: i64,
}

impl LocalAccount {
    /// What the account's row key is derived from: one email can sit in two organizations.
    pub fn label(&self, prefix: &str) -> String {
        label(prefix, &self.email, &self.organization_uuid)
    }

    /// The `account` row values: user settings plus identity.
    pub fn values(&self) -> Values {
        let mut values: Values = self.settings.clone().into_iter().collect();
        values.insert("email".into(), Value::String(self.email.clone()));
        values.insert(
            "organizationUuid".into(),
            Value::String(self.organization_uuid.clone()),
        );
        values.insert(
            "organizationName".into(),
            Value::String(self.organization_name.clone()),
        );
        values
    }
}

pub fn label(prefix: &str, email: &str, org: &str) -> String {
    format!("{prefix}:{}|{org}", email.trim().to_lowercase())
}

pub fn read_accounts(switcher: &Switcher) -> Result<(Vec<LocalAccount>, i64), SyncError> {
    let data = switcher
        .get_sequence_data()
        .map_err(local)?
        .unwrap_or_default();
    let text = |rec: &Value, key: &str| {
        rec.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let accounts = data
        .get("accounts")
        .and_then(Value::as_object)
        .map(|accounts| {
            accounts
                .iter()
                .filter(|(_, rec)| !text(rec, "email").is_empty())
                // A slot from a team share is the sharer's account, not this user's: it never
                // travels in the user's own rows (`docs/team-share-plan.md`).
                .filter(|(_, rec)| rec.get(SHARED_FIELD).is_none_or(Value::is_null))
                .map(|(num, rec)| LocalAccount {
                    num: num.clone(),
                    email: text(rec, "email"),
                    organization_uuid: text(rec, "organizationUuid"),
                    organization_name: text(rec, "organizationName"),
                    settings: Switcher::carried_settings(rec.as_object()),
                    token_set_at: rec.get(TOKEN_SET_AT).and_then(Value::as_i64).unwrap_or(0),
                    added_at: text(rec, "added")
                        .parse::<jiff::Timestamp>()
                        .map_or(0, |t| t.as_second())
                        .max(rec.get(TOKEN_SET_AT).and_then(Value::as_i64).unwrap_or(0))
                        .max(rec.get(SIGNED_IN_AT).and_then(Value::as_i64).unwrap_or(0)),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((accounts, mtime(switcher.sequence_file())))
}

/// The emails of the slots that came from a team share, lowercased.
pub fn shared_emails(switcher: &Switcher) -> Vec<String> {
    switcher
        .shared_slots()
        .unwrap_or_default()
        .into_iter()
        .map(|(num, _)| {
            switcher
                .account_email(&num)
                .unwrap_or_default()
                .to_lowercase()
        })
        .collect()
}

/// The key or token of an API-key or setup-token account; `None` for a browser login.
pub fn token_of(switcher: &Switcher, account: &LocalAccount) -> Option<String> {
    slot_token(switcher, &account.num, &account.email)
}

/// The key or token of slot `num` when it is an API-key or setup-token account.
pub fn slot_token(switcher: &Switcher, num: &str, email: &str) -> Option<String> {
    let creds = switcher.read_account_credentials(num, email, false);
    let creds = creds.trim();
    if looks_like_api_key(Some(creds)) {
        return Some(creds.to_owned());
    }
    let value: Value = serde_json::from_str(creds).ok()?;
    let oauth = value.get("claudeAiOauth")?.as_object()?;
    if !crate::oauth::is_setup_token(Some(oauth)) {
        return None;
    }
    oauth
        .get("accessToken")
        .and_then(Value::as_str)
        .map(str::to_owned)
}
