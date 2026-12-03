//! On every machine of a member: the share rows addressed to this user become read-only slots
//! (`docs/team-share-plan.md`, "On a member's machines").

use std::collections::BTreeSet;

use log::warn;

use super::shares::{ShareBody, open_body};
use super::{ShareRow, TeamReport, TeamResult};
use crate::switcher::Switcher;
use crate::switcher::shared::{SharedMark, SharedSlot, SlotChange};
use crate::sync::SyncError;
use crate::sync::crypto::SyncKey;

/// A share addressed to this user that opened with the sync key.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub team_name: String,
    pub body: ShareBody,
}

/// Open the rows addressed to `me`. A row that does not open (encrypted to another recipient, or
/// not a share body) fails closed: no slot, and a warning.
pub fn open_rows(
    key: &SyncKey,
    me: &str,
    team: &str,
    team_name: &str,
    rows: &[ShareRow],
    warnings: &mut Vec<String>,
) -> Vec<Opened> {
    let mut out = Vec::new();
    for row in rows.iter().filter(|r| r.member_id == me) {
        let body = row
            .body
            .as_deref()
            .and_then(|b| open_body(key, b))
            .filter(|b| b.is_valid_for(team, &row.share_id));
        match body {
            Some(body) => out.push(Opened {
                team_name: team_name.to_owned(),
                body,
            }),
            None => {
                warn!(
                    "team {team_name}: share {} did not open with this user's sync key",
                    row.share_id
                );
                warnings.push(format!(
                    "a share in team {team_name} did not open with your sync key; ask the admin \
                     to share it again"
                ));
            }
        }
    }
    out
}

fn local(err: crate::Error) -> SyncError {
    SyncError::Local(err.to_string())
}

/// Bring the shared slots in line with `opened`. `read` holds the teams whose shares were read
/// this time and `listed` every team this user is an active member of: a shared slot goes when
/// its team was read and no longer shares it, or when the user is no longer in its team; a team
/// that could not be read keeps its slots. Own slots marked `teamScope` are unmarked the same way.
pub fn apply(
    switcher: &Switcher,
    opened: &[Opened],
    read: &BTreeSet<String>,
    listed: &BTreeSet<String>,
    report: &mut TeamReport,
) -> TeamResult<()> {
    report.shares = opened.len();
    let mut kept = BTreeSet::new();
    for o in opened {
        let slot = SharedSlot {
            mark: SharedMark {
                team_id: o.body.team_id.clone(),
                team_name: o.team_name.clone(),
                share_id: o.body.share_id.clone(),
                shared_by: o.body.shared_by.clone(),
            },
            email: o.body.email.clone(),
            org: o.body.org.clone().unwrap_or_default(),
            is_api_key: o.body.is_api_key(),
            token: o.body.token.clone(),
            alias: o.body.alias.clone(),
        };
        match switcher.upsert_shared_slot(&slot).map_err(local)? {
            SlotChange::Added(num) => {
                report.added += 1;
                kept.insert(num);
            }
            SlotChange::Updated(num) => {
                report.updated += 1;
                kept.insert(num);
            }
            SlotChange::Unchanged(num) | SlotChange::Own(num) => {
                kept.insert(num);
            }
        }
    }
    let gone = |team: &str| !listed.contains(team) || read.contains(team);
    for (num, mark) in switcher.shared_slots().map_err(local)? {
        if kept.contains(&num) || !gone(&mark.team_id) {
            continue;
        }
        if let Some(warning) = switcher.remove_shared_slot(&num).map_err(local)? {
            report.warnings.push(warning);
        }
        report.removed += 1;
    }
    for (num, team) in switcher.team_scoped_slots() {
        if !kept.contains(&num) && gone(&team) {
            switcher.set_team_scope(&num, None).map_err(local)?;
        }
    }
    Ok(())
}
