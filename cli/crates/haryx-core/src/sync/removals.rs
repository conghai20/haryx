//! Removing an account from every machine (`remove --everywhere`).
//!
//! A missing row never means "delete" (see [`super`]), so a removal is written down: one
//! `provider-account` row maps the account's row ids to when they were removed. Each machine takes
//! the accounts it names off itself on its next sync, and drops their rows from the server.
//!
//! Adding the account again anywhere ends the removal: an account added after it, or one that is
//! back on a machine that had already applied it, stays, and its ids leave the row.
//!
//! An older HaryX ignores the row, so a machine keeps the account until it updates; what it uploads
//! meanwhile is dropped again and never imported.
// ponytail: ids are never pruned (about 100 bytes each); expire old ones if the row nears 256 KiB.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::crypto::SyncKey;
use super::merge::Values;
use super::roster::{self, CLAUDE, Entry};
use super::state::State;
use super::{
    ATTEMPTS, Context, KIND_ACCOUNT, KIND_PROVIDER_ACCOUNT, Report, Server, SyncError, open_rows,
    require_key, same_key, write_row,
};

const PROVIDER: &str = "removed";
const LABEL: &str = "removed-accounts";

/// The removals the server holds: row id → when (Unix seconds).
struct Removals {
    row_key: String,
    at: BTreeMap<String, i64>,
    version: Option<i64>,
}

impl Removals {
    /// `None`: written by a newer HaryX in a shape this one does not read.
    fn load(key: &SyncKey, server: &Server) -> Option<Removals> {
        let row_key = key.row_key(LABEL);
        let at = (KIND_PROVIDER_ACCOUNT.to_owned(), row_key.clone());
        let broken = server.broken.get(&at).copied();
        if let Some((_, true)) = broken {
            return None;
        }
        let doc = server.docs.get(&at);
        let removed = doc
            .and_then(|r| r.doc.values.get("removed"))
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(id, at)| Some((id.clone(), at.as_i64()?)))
                    .collect()
            })
            .unwrap_or_default();
        Some(Removals {
            row_key,
            at: removed,
            version: doc.map(|r| r.version).or(broken.map(|(v, _)| v)),
        })
    }

    /// `Ok(false)`: another machine wrote first.
    fn save(&self, ctx: &Context<'_>, key: &SyncKey) -> Result<bool, SyncError> {
        let values: Values = [
            ("provider".to_owned(), json!(PROVIDER)),
            ("removed".to_owned(), json!(self.at)),
        ]
        .into();
        write_row(
            ctx,
            key,
            KIND_PROVIDER_ACCOUNT,
            &self.row_key,
            values,
            ctx.now,
            self.version,
        )
        .map(|row| row.is_some())
    }
}

/// Take what other machines removed off this one, before anything here is synced.
/// `Ok(false)`: another machine wrote first; start over.
pub(super) fn apply(
    ctx: &Context<'_>,
    key: &SyncKey,
    state: &mut State,
    server: &mut Server,
    report: &mut Report,
) -> Result<bool, SyncError> {
    let Some(mut removals) = Removals::load(key, server) else {
        return Ok(true);
    };
    if removals.at.is_empty() {
        state.removals.clear();
        return Ok(true);
    }
    // A retried pass starts over, but what an earlier try removed stays reported.
    report.skipped.clear();
    let mut problems = Vec::new();
    let mut failed: BTreeSet<String> = BTreeSet::new();
    let mut ended = false;
    for entry in roster::entries(ctx, key, &mut problems)? {
        let hits: Vec<(&String, i64)> = entry
            .rows
            .iter()
            .filter_map(|id| Some((id, *removals.at.get(id)?)))
            .collect();
        let Some(removed_at) = hits.iter().map(|(_, at)| *at).max() else {
            continue;
        };
        let applied_before = hits
            .iter()
            .any(|(id, at)| state.removals.get(*id) == Some(at));
        if applied_before || entry.added_at > removed_at {
            for id in &entry.rows {
                removals.at.remove(id);
            }
            ended = true;
            continue;
        }
        match roster::remove(ctx, &entry) {
            Ok(()) => {
                report.changed(entry.id.split_once('/').map_or("", |(kind, _)| kind));
                report.removed.push(entry.name);
            }
            Err(e) => {
                report.skipped.push(format!(
                    "{}: removed on another machine, but not yet here: {e}",
                    entry.name
                ));
                failed.extend(entry.rows);
            }
        }
    }
    if ended {
        if !removals.save(ctx, key)? {
            return Ok(false);
        }
        report.pushed += 1;
    }
    // Antigravity's are the only accounts named by a `provider-account` row.
    let unnamed = roster::has_unnamed_antigravity(ctx);
    drop_rows(ctx, server, removals.at.keys())?;
    for (id, at) in &removals.at {
        // Forgotten here too, so the account is offered again when some machine adds it back.
        state.rows.remove(id);
        server.removed.insert(id.clone());
        // An account that could not be read may still be the removed one: look again next time.
        let unknown = !problems.is_empty() || (unnamed && id.starts_with(KIND_PROVIDER_ACCOUNT));
        if !unknown && !failed.contains(id) {
            state.removals.insert(id.clone(), *at);
        }
    }
    state.removals.retain(|id, _| removals.at.contains_key(id));
    Ok(true)
}

/// Delete the rows `ids` name, where the server has them.
fn drop_rows<'i>(
    ctx: &Context<'_>,
    server: &mut Server,
    ids: impl Iterator<Item = &'i String>,
) -> Result<(), SyncError> {
    for id in ids {
        let Some((kind, row_key)) = id.split_once('/') else {
            continue;
        };
        let at = (kind.to_owned(), row_key.to_owned());
        if server.docs.remove(&at).is_some() {
            ctx.remote.delete(kind, row_key)?;
        }
    }
    Ok(())
}

/// Record that account `num` of `provider` is removed from every machine. The caller then removes it
/// here; should that fail, the next sync does it.
pub fn remove_everywhere(ctx: &Context<'_>, provider: &str, num: &str) -> Result<(), SyncError> {
    let key = require_key(ctx)?;
    for _ in 0..ATTEMPTS {
        let rows = ctx.remote.list()?;
        same_key(ctx, &key, &rows)?;
        let mut server = open_rows(&key, &rows);
        let mut problems = Vec::new();
        let here = roster::entries(ctx, &key, &mut problems)?;
        let entry = here
            .iter()
            .find(|e| e.provider == provider && e.num == num)
            .ok_or_else(|| {
                SyncError::Invalid(format!(
                    "This account does not sync, so other machines cannot match it (a team share, or \
                     signed out{}). Nothing was removed. Without --everywhere it is removed from this \
                     machine only.",
                    problems
                        .first()
                        .map(|p| format!("; {p}"))
                        .unwrap_or_default()
                ))
            })?;
        let mut removals = Removals::load(&key, &server).ok_or_else(|| {
            SyncError::Invalid(
                "The list of removed accounts was written by a newer HaryX. Update this one first."
                    .into(),
            )
        })?;
        let ids = every_row(&key, entry, &here, &server);
        removals
            .at
            .extend(ids.iter().map(|id| (id.clone(), ctx.now)));
        if !removals.save(ctx, &key)? {
            continue;
        }
        return drop_rows(ctx, &mut server, ids.iter());
    }
    Err(SyncError::Busy)
}

/// The rows `entry` has on any machine. A Claude account added by token has no organization, so the
/// same account sits under two ids; they are one unless its email is in several organizations.
fn every_row(key: &SyncKey, entry: &Entry, here: &[Entry], server: &Server) -> BTreeSet<String> {
    let mut ids: BTreeSet<String> = entry.rows.iter().cloned().collect();
    let Some(email) = entry.email.as_deref().filter(|_| entry.provider == CLAUDE) else {
        return ids;
    };
    let text = |values: &Values, field: &str| {
        values
            .get(field)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let there = server
        .docs
        .iter()
        .filter(|((kind, _), r)| {
            kind == KIND_ACCOUNT && text(&r.doc.values, "email").eq_ignore_ascii_case(email)
        })
        .map(|(_, r)| text(&r.doc.values, "organizationUuid"));
    let orgs: BTreeSet<String> = here
        .iter()
        .filter(|e| {
            e.provider == CLAUDE
                && e.email
                    .as_deref()
                    .is_some_and(|x| x.eq_ignore_ascii_case(email))
        })
        .filter_map(|e| e.organization_uuid.clone())
        .chain(there)
        .filter(|org| !org.is_empty())
        .collect();
    if orgs.len() <= 1 {
        for org in orgs.iter().map(String::as_str).chain([""]) {
            ids.extend(roster::claude_rows(key, email, org));
        }
    }
    ids
}
