//! One person, one slot. An add without `--slot` whose email (in any letter case) already has a
//! slot in the other credential form lands in that slot and keeps its settings and folder
//! mappings, instead of opening a duplicate: a setup token over a browser login, or a browser
//! login over a setup token. Sync already matches the two forms by email alone.

use serde_json::Value;

use super::add::{Placement, account, text};
use super::{JsonObject, Switcher};
use crate::error::{Error, Result};
use crate::mappings::MappingStore;

/// Where a setup token for an email lands when no slot was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TokenHome {
    /// No slot holds the email: the next free slot.
    New,
    /// A slot without an org holds it (a token, or a login with no org): updated in place, under
    /// the email as that slot stores it.
    Update { email: String },
    /// One browser login holds it: the token replaces that login in its slot.
    Replace { num: String, email: String },
}

/// Slots whose email equals `email` ignoring ASCII case, lowest number first.
fn same_email_slots(data: &JsonObject, email: &str) -> Vec<String> {
    let mut slots: Vec<String> = data
        .get("accounts")
        .and_then(Value::as_object)
        .map(|accounts| {
            accounts
                .iter()
                .filter(|(_, record)| {
                    record
                        .get("email")
                        .and_then(Value::as_str)
                        .is_some_and(|e| e.eq_ignore_ascii_case(email))
                })
                .map(|(num, _)| num.clone())
                .collect()
        })
        .unwrap_or_default();
    slots.sort_by_key(|num| num.parse::<i64>().unwrap_or(i64::MAX));
    slots
}

fn is_api_key(record: Option<&JsonObject>) -> bool {
    text(record, "kind") == "api_key"
}

/// A setup-token slot: no account UUID, no org, and not an API key.
fn is_setup_token(record: Option<&JsonObject>) -> bool {
    !is_api_key(record)
        && text(record, "uuid").is_empty()
        && text(record, "organizationUuid").is_empty()
}

impl Switcher {
    /// Where a setup token for `email` lands when no slot was given.
    pub(super) fn token_home(&self, email: &str) -> Result<TokenHome> {
        let data = self.sequence()?;
        let slots: Vec<String> = same_email_slots(&data, email)
            .into_iter()
            .filter(|num| !is_api_key(account(&data, num)))
            .collect();
        if let Some(num) = slots
            .iter()
            .find(|num| text(account(&data, num), "organizationUuid").is_empty())
        {
            return Ok(TokenHome::Update {
                email: text(account(&data, num), "email"),
            });
        }
        match slots.as_slice() {
            [] => Ok(TokenHome::New),
            [num] => Ok(TokenHome::Replace {
                num: num.clone(),
                email: text(account(&data, num), "email"),
            }),
            _ => Err(Error::Validation(format!(
                "{email} is signed in through several organizations (slots {}). Pass --slot with \
                 the one this token replaces.",
                slots.join(", ")
            ))),
        }
    }

    /// The setup-token slot a new browser login of `email` replaces, if any.
    pub(super) fn token_slot_for_login(&self, email: &str) -> Result<Option<String>> {
        let data = self.sequence()?;
        Ok(same_email_slots(&data, email)
            .into_iter()
            .find(|num| is_setup_token(account(&data, num))))
    }

    /// A placement over slot `num` that carries its settings. Its folder mappings move with
    /// [`Switcher::carry_mappings`] once the add is past its checks.
    pub(super) fn replace_in_place(&self, num: &str) -> Result<Placement> {
        let data = self.sequence()?;
        let record = account(&data, num);
        Ok(Placement {
            num: num.to_owned(),
            displace: Some((
                num.to_owned(),
                text(record, "email"),
                text(record, "organizationUuid"),
            )),
            migrate_from: None,
            carried: Self::carried_settings(record),
        })
    }

    /// Point the replaced slot's folder mappings at the account that takes its place.
    pub(super) fn carry_mappings(
        &self,
        placement: &Placement,
        email: &str,
        org: &str,
    ) -> Result<()> {
        let Some((_, d_email, d_org)) = &placement.displace else {
            return Ok(());
        };
        MappingStore::new(&self.backup_dir).reassign_account(d_email, d_org, email, org)?;
        Ok(())
    }
}
