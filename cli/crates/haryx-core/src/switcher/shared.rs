//! Slots that came from a team share (`docs/team-share-plan.md`, "Member side").
//!
//! A shared slot carries `shared: {teamId, teamName, shareId, sharedBy}` in its record. Its token,
//! email and org are the sharer's: nothing but the team sync writes them, and every other path
//! that would ([`Switcher::store_token_account`], a re-login, a placement over it) is refused with
//! [`Error::SharedReadOnly`]. The user's own fields (alias, priority, threshold, groups, disabled)
//! keep working. An own slot of an account that is also shared in a team carries
//! `teamScope: teamId` instead, so its usage is coordinated through the team's rows.

use serde_json::{Map, Value, json};

use super::add::{account, sequence_insert_sorted, sequence_remove, text};
use super::policy::{record_mut, sequence_numbers};
use super::{JsonObject, Switcher, accounts};
use crate::error::{Error, Result};
use crate::models::{get_timestamp, normalize_alias};

/// The record key of a shared slot's origin.
pub const SHARED_FIELD: &str = "shared";
/// The record key of an own slot whose account is shared in a team.
pub const TEAM_SCOPE_FIELD: &str = "teamScope";

/// Where a shared slot came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedMark {
    pub team_id: String,
    pub team_name: String,
    pub share_id: String,
    pub shared_by: String,
}

impl SharedMark {
    fn of(record: Option<&JsonObject>) -> Option<Self> {
        let shared = record?.get(SHARED_FIELD)?.as_object()?;
        let field = |k: &str| {
            shared
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Some(SharedMark {
            team_id: field("teamId"),
            team_name: field("teamName"),
            share_id: field("shareId"),
            shared_by: field("sharedBy"),
        })
    }

    fn to_json(&self) -> Value {
        json!({"teamId": self.team_id, "teamName": self.team_name,
               "shareId": self.share_id, "sharedBy": self.shared_by})
    }
}

/// One share as the team sync wants it on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedSlot {
    pub mark: SharedMark,
    pub email: String,
    pub org: String,
    pub is_api_key: bool,
    pub token: String,
    /// The sharer's alias, taken when the slot is created and no other slot has it.
    pub alias: Option<String>,
}

/// What [`Switcher::upsert_shared_slot`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotChange {
    Added(String),
    /// The token or the team's name changed.
    Updated(String),
    Unchanged(String),
    /// This machine has the account as its own slot: it is left alone and marked `teamScope`.
    Own(String),
}

/// The `shared` of slot `num` in `list --json`: `{teamId, teamName, sharedBy}`, or `None`.
pub(super) fn list_json(data: &JsonObject, num: &str) -> Option<Value> {
    let mark = SharedMark::of(account(data, num))?;
    Some(json!({"teamId": mark.team_id, "teamName": mark.team_name, "sharedBy": mark.shared_by}))
}

/// The message of [`Error::SharedReadOnly`] for slot `num`.
pub fn read_only(num: &str, mark: &SharedMark) -> Error {
    Error::SharedReadOnly(format!(
        "Account-{num} is shared with you by {} in team {}: its token, email and organization \
         can't be changed here. Alias, priority, threshold and groups still can.",
        mark.shared_by, mark.team_name
    ))
}

/// The credentials and `.claude.json` of a token slot, as `add-token` writes them.
pub(super) fn token_files(token: &str, email: &str, is_api_key: bool) -> (String, String) {
    let credentials = if is_api_key {
        token.to_owned()
    } else {
        json!({"claudeAiOauth": {"accessToken": token,
                                 "scopes": crate::oauth::SETUP_TOKEN_SCOPES}})
        .to_string()
    };
    let config = json!({"oauthAccount": {"emailAddress": email, "accountUuid": "",
        "organizationUuid": null, "organizationName": null}})
    .to_string();
    (credentials, config)
}

fn same_email(record: Option<&JsonObject>, email: &str) -> bool {
    text(record, "email").eq_ignore_ascii_case(email.trim())
}

impl Switcher {
    /// The shared slots, by number.
    pub fn shared_slots(&self) -> Result<Vec<(String, SharedMark)>> {
        let data = self.sequence_or_empty()?;
        Ok(accounts(&data)
            .map(|a| {
                a.keys()
                    .filter_map(|num| Some((num.clone(), SharedMark::of(account(&data, num))?)))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Where slot `num` came from, when it came from a team.
    pub fn shared_mark(&self, num: &str) -> Option<SharedMark> {
        let data = self.sequence_or_empty().ok()?;
        SharedMark::of(account(&data, num))
    }

    /// The team each slot's usage is coordinated in: shared slots and own slots marked
    /// `teamScope`. Slots not listed use the user's own rows.
    pub fn usage_teams(&self) -> std::collections::BTreeMap<String, String> {
        let data = self.sequence_or_empty().unwrap_or_default();
        let Some(all) = accounts(&data) else {
            return Default::default();
        };
        all.keys()
            .filter_map(|num| {
                let rec = account(&data, num);
                let team = SharedMark::of(rec).map(|m| m.team_id).or_else(|| {
                    rec?.get(TEAM_SCOPE_FIELD)
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })?;
                (!team.is_empty()).then(|| (num.clone(), team))
            })
            .collect()
    }

    /// Refuse when a write of token, email or org would land in shared slot `num`.
    pub(crate) fn refuse_shared(&self, num: &str) -> Result<()> {
        match self.shared_mark(num) {
            Some(mark) => Err(read_only(num, &mark)),
            None => Ok(()),
        }
    }

    /// Refuse when a token for `email` would update a shared slot.
    pub(crate) fn refuse_shared_email(&self, email: &str) -> Result<()> {
        let data = self.sequence_or_empty()?;
        let Some(all) = accounts(&data) else {
            return Ok(());
        };
        for num in all.keys() {
            let rec = account(&data, num);
            if same_email(rec, email)
                && let Some(mark) = SharedMark::of(rec)
            {
                return Err(read_only(num, &mark));
            }
        }
        Ok(())
    }

    /// Create or update the slot of one share. An own slot of the same email is never touched
    /// beyond its `teamScope` mark.
    pub fn upsert_shared_slot(&self, slot: &SharedSlot) -> Result<SlotChange> {
        self.setup_directories()?;
        self.init_sequence_file()?;
        let data = self.sequence_or_empty()?;
        let nums: Vec<String> = accounts(&data)
            .map(|a| a.keys().cloned().collect())
            .unwrap_or_default();
        let existing = nums.iter().find(|n| {
            SharedMark::of(account(&data, n))
                .is_some_and(|m| m.share_id == slot.mark.share_id && m.team_id == slot.mark.team_id)
        });
        if let Some(num) = existing {
            return self.update_shared_slot(num, slot);
        }
        if let Some(num) = nums
            .iter()
            .find(|n| same_email(account(&data, n), &slot.email))
        {
            if SharedMark::of(account(&data, num)).is_none() {
                self.set_team_scope(num, Some(&slot.mark.team_id))?;
            }
            return Ok(SlotChange::Own(num.clone()));
        }
        self.add_shared_slot(slot).map(SlotChange::Added)
    }

    fn update_shared_slot(&self, num: &str, slot: &SharedSlot) -> Result<SlotChange> {
        let data = self.sequence_or_empty()?;
        let rec = account(&data, num);
        let email = text(rec, "email");
        let current = self.read_account_credentials(num, &email, false);
        let (credentials, config) = token_files(&slot.token, &slot.email, slot.is_api_key);
        let token_changed = current.trim() != credentials.trim()
            && !current.contains(&format!("\"{}\"", slot.token));
        let mark_changed = SharedMark::of(rec).as_ref() != Some(&slot.mark);
        if !token_changed && !mark_changed {
            return Ok(SlotChange::Unchanged(num.to_owned()));
        }
        if token_changed {
            self.write_account_credentials(num, &email, &credentials)?;
            self.write_account_config(num, &email, &config)?;
            self.clear_dead(num, &email, "");
        }
        let mut data = self.sequence_or_empty()?;
        if let Some(rec) = record_mut(&mut data, num) {
            rec.insert(SHARED_FIELD.into(), slot.mark.to_json());
        }
        data.insert("lastUpdated".into(), json!(get_timestamp()));
        self.write_json(&self.sequence_file, &data)?;
        log::info!("Updated shared account {num}: {email}");
        Ok(SlotChange::Updated(num.to_owned()))
    }

    fn add_shared_slot(&self, slot: &SharedSlot) -> Result<String> {
        let num = self.get_next_account_number()?.to_string();
        let email = slot.email.trim().to_owned();
        let (credentials, config) = token_files(&slot.token, &email, slot.is_api_key);
        self.write_account_credentials(&num, &email, &credentials)?;
        self.write_account_config(&num, &email, &config)?;
        self.clear_dead(&num, &email, "");

        let mut data = self.sequence_or_empty()?;
        let taken: Vec<String> = accounts(&data)
            .map(|a| {
                a.values()
                    .filter_map(|r| r.get("alias").and_then(Value::as_str))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let mut record = Map::new();
        record.insert("email".into(), json!(email));
        record.insert("uuid".into(), json!(""));
        record.insert("organizationUuid".into(), json!(slot.org));
        record.insert("organizationName".into(), json!(""));
        record.insert("added".into(), json!(get_timestamp()));
        if slot.is_api_key {
            record.insert("kind".into(), json!("api_key"));
        }
        if let Some(alias) = slot
            .alias
            .as_deref()
            .and_then(|a| normalize_alias(a).ok())
            .filter(|a| !taken.contains(a))
        {
            record.insert("alias".into(), json!(alias));
        }
        record.insert(SHARED_FIELD.into(), slot.mark.to_json());
        data.entry("accounts")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .map(|a| a.insert(num.clone(), Value::Object(record)));
        sequence_insert_sorted(&mut data, &num);
        data.insert("lastUpdated".into(), json!(get_timestamp()));
        self.write_json(&self.sequence_file, &data)?;
        log::info!("Added shared account {num}: {email}");
        Ok(num)
    }

    /// Mark (or unmark, with `None`) own slot `num` as coordinated in team `team`.
    pub fn set_team_scope(&self, num: &str, team: Option<&str>) -> Result<()> {
        let mut data = self.sequence_or_empty()?;
        let Some(rec) = record_mut(&mut data, num) else {
            return Ok(());
        };
        let current = rec.get(TEAM_SCOPE_FIELD).and_then(Value::as_str);
        if current == team {
            return Ok(());
        }
        match team {
            Some(team) => rec.insert(TEAM_SCOPE_FIELD.into(), json!(team)),
            None => rec.shift_remove(TEAM_SCOPE_FIELD),
        };
        self.write_json(&self.sequence_file, &data)
    }

    /// Own slots marked `teamScope`, by number.
    pub fn team_scoped_slots(&self) -> Vec<(String, String)> {
        let data = self.sequence_or_empty().unwrap_or_default();
        accounts(&data)
            .map(|a| {
                a.iter()
                    .filter_map(|(num, rec)| {
                        let team = rec.get(TEAM_SCOPE_FIELD)?.as_str()?;
                        Some((num.clone(), team.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Remove shared slot `num`, its share gone. When it is the active account, this machine
    /// switches to another account first; when there is none to switch to, the slot is removed
    /// anyway and the returned warning says so.
    pub fn remove_shared_slot(&self, num: &str) -> Result<Option<String>> {
        let data = self.sequence_or_empty()?;
        let rec = account(&data, num).cloned();
        let Some(rec) = rec else {
            return Ok(None);
        };
        if SharedMark::of(Some(&rec)).is_none() {
            return Ok(None);
        }
        let email = text(Some(&rec), "email");
        let mut warning = None;
        if super::policy::active_number(&data).as_deref() == Some(num) {
            warning = self.switch_off(num, &email);
        }
        self.delete_account_files(num, &email)?;
        let mut data = self.sequence_or_empty()?;
        if let Some(all) = data.get_mut("accounts").and_then(Value::as_object_mut) {
            all.remove(num);
        }
        sequence_remove(&mut data, num);
        data.insert("lastUpdated".into(), json!(get_timestamp()));
        self.write_json(&self.sequence_file, &data)?;
        log::info!("Removed shared account {num}: {email}");
        self.prune_mappings(&email, &text(Some(&rec), "organizationUuid"))?;
        Ok(warning)
    }

    /// Switch away from active slot `num` to the first other account in rotation. A warning when
    /// that was not possible.
    fn switch_off(&self, num: &str, email: &str) -> Option<String> {
        let data = self.sequence_or_empty().unwrap_or_default();
        let target = self
            .switchable_account_numbers()
            .unwrap_or_default()
            .into_iter()
            .chain(sequence_numbers(&data))
            .find(|n| n != num && SharedMark::of(account(&data, n)).is_none())
            .or_else(|| {
                self.switchable_account_numbers()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|n| n != num)
            });
        let Some(target) = target else {
            return Some(format!(
                "Account-{num} ({email}) was active and no other account is managed, so Claude \
                 Code keeps its credentials until you sign in or switch"
            ));
        };
        match self.perform_switch(&target, false, false, None) {
            Ok(_) => None,
            Err(err) => Some(format!(
                "Account-{num} ({email}) was active and switching to Account-{target} failed \
                 ({err}); switch before using Claude Code"
            )),
        }
    }
}
