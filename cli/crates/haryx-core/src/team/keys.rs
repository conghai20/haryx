//! The recipient this user publishes, and the team keys.
//!
//! A team key is an age identity ([`SyncKey`] — the same kind of key as the sync key), one per
//! team and epoch, wrapped to every active member's recipient (`PUT /teams/{team}/keys`). An admin
//! creates epoch 1 when the team is made, wraps the key for members approved since, and makes a
//! new epoch when a member is removed. Every member fetches its wrap (`GET …/keys/me`) on sync and
//! keeps the opened key in the vault, so the usage collector can reach the team's rows offline of
//! `haryx sync`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use log::warn;
use serde::{Deserialize, Serialize};

use super::{Member, TeamContext, TeamDetail, TeamError, TeamResult};
use crate::account::Vault;
use crate::account::vault::write_private;
use crate::sync::SyncError;
use crate::sync::crypto::{SyncKey, fingerprint, seal_to};

/// The vault entry of this machine's team keys.
const VAULT_NAME: &str = "team-keys";
/// `<store>/sync/<STATE_FILE>`: what this machine published last (no secret in it).
const STATE_FILE: &str = "team.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoredKeys {
    user: String,
    project: String,
    /// teamId → its key at `epoch`.
    keys: BTreeMap<String, StoredKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredKey {
    epoch: i64,
    key: String,
}

fn read_stored(vault: &Vault, user: &str, project: &str) -> StoredKeys {
    let fresh = || StoredKeys {
        user: user.to_owned(),
        project: project.to_owned(),
        keys: BTreeMap::new(),
    };
    match vault.read(VAULT_NAME) {
        Ok(Some(text)) => serde_json::from_str::<StoredKeys>(&text)
            .ok()
            .filter(|s| s.user == user && s.project == project)
            .unwrap_or_else(fresh),
        _ => fresh(),
    }
}

fn write_stored(vault: &Vault, stored: &StoredKeys) -> TeamResult<()> {
    let text = serde_json::to_string(stored).map_err(|e| SyncError::Local(e.to_string()))?;
    vault.write(VAULT_NAME, &text).map_err(SyncError::Account)?;
    Ok(())
}

/// The team keys this machine holds for `user`/`project`, by team id.
pub fn load(vault: &Vault, user: &str, project: &str) -> BTreeMap<String, SyncKey> {
    read_stored(vault, user, project)
        .keys
        .into_iter()
        .filter_map(|(team, k)| Some((team, SyncKey::from_secret(&k.key).ok()?)))
        .collect()
}

/// The epoch of the team key this machine holds for `team`.
pub fn held_epoch(vault: &Vault, user: &str, project: &str, team: &str) -> Option<i64> {
    read_stored(vault, user, project)
        .keys
        .get(team)
        .map(|k| k.epoch)
}

fn remember(ctx: &TeamContext<'_>, team: &str, epoch: i64, key: &SyncKey) -> TeamResult<()> {
    let mut stored = read_stored(ctx.vault, ctx.user, ctx.project);
    stored.keys.insert(
        team.to_owned(),
        StoredKey {
            epoch,
            key: key.to_secret(),
        },
    );
    write_stored(ctx.vault, &stored)
}

fn forget(ctx: &TeamContext<'_>, team: &str) -> TeamResult<()> {
    let mut stored = read_stored(ctx.vault, ctx.user, ctx.project);
    if stored.keys.remove(team).is_some() {
        write_stored(ctx.vault, &stored)?;
    }
    Ok(())
}

/// Drop the keys of teams this user is no longer an active member of.
pub fn forget_except(ctx: &TeamContext<'_>, teams: &[String]) -> TeamResult<()> {
    let mut stored = read_stored(ctx.vault, ctx.user, ctx.project);
    let before = stored.keys.len();
    stored.keys.retain(|team, _| teams.contains(team));
    if stored.keys.len() != before {
        write_stored(ctx.vault, &stored)?;
    }
    Ok(())
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Published {
    user: String,
    project: String,
    recipient: String,
}

fn state_path(ctx: &TeamContext<'_>) -> PathBuf {
    ctx.root.join("sync").join(STATE_FILE)
}

/// `PUT /me/recipient` with this machine's sync key, unless it is what was published last.
pub fn publish_recipient(ctx: &TeamContext<'_>) -> TeamResult<bool> {
    let recipient = ctx.key.recipient();
    let last: Option<Published> = std::fs::read_to_string(state_path(ctx))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    if last
        .is_some_and(|p| p.user == ctx.user && p.project == ctx.project && p.recipient == recipient)
    {
        return Ok(false);
    }
    ctx.server
        .put_recipient(&recipient, &fingerprint(&recipient))?;
    let published = Published {
        user: ctx.user.to_owned(),
        project: ctx.project.to_owned(),
        recipient,
    };
    let text = serde_json::to_string(&published).map_err(|e| SyncError::Local(e.to_string()))?;
    write_private(&ctx.root.join("sync"), STATE_FILE, text).map_err(SyncError::Account)?;
    Ok(true)
}

/// Fetch this user's wrap of `team`'s key and keep it. No wrap (not yet given one after a new
/// epoch): the old key is dropped, as rows at an older epoch are gone.
pub fn fetch(ctx: &TeamContext<'_>, team: &str) -> TeamResult<Option<SyncKey>> {
    let Some((epoch, wrapped)) = ctx.server.my_key(team)? else {
        forget(ctx, team)?;
        return Ok(None);
    };
    if held_epoch(ctx.vault, ctx.user, ctx.project, team) == Some(epoch)
        && let Some(key) = load(ctx.vault, ctx.user, ctx.project).remove(team)
    {
        return Ok(Some(key));
    }
    let key = ctx
        .key
        .open(&wrapped)
        .and_then(|plain| String::from_utf8(plain).ok())
        .and_then(|secret| SyncKey::from_secret(&secret).ok());
    let Some(key) = key else {
        warn!("team {team}: the team key did not open with this user's sync key");
        forget(ctx, team)?;
        return Err(TeamError::Invalid(
            "the team key did not open with your sync key; an admin's next sync wraps it again"
                .into(),
        ));
    };
    remember(ctx, team, epoch, &key)?;
    Ok(Some(key))
}

/// The members a key is wrapped for: active, with a recipient whose fingerprint is the one the
/// server lists (a mismatch is skipped and logged rather than trusted).
fn wrappable(detail: &TeamDetail) -> Vec<&Member> {
    detail
        .active_members()
        .filter(|m| match (&m.recipient, &m.fingerprint) {
            (Some(r), Some(f)) if fingerprint(r) == *f => true,
            (Some(_), _) => {
                warn!(
                    "team {}: member {} has a recipient that does not match its fingerprint",
                    detail.name, m.user_id
                );
                false
            }
            _ => false,
        })
        .collect()
}

fn wrap_for<'m>(
    key: &SyncKey,
    members: impl Iterator<Item = &'m Member>,
) -> TeamResult<BTreeMap<String, String>> {
    let secret = key.to_secret();
    members
        .map(|m| {
            let recipient = m.recipient.as_deref().unwrap_or_default();
            Ok((m.user_id.clone(), seal_to(recipient, secret.as_bytes())?))
        })
        .collect()
}

/// A new epoch: a fresh key wrapped for every active member. The server deletes the older keys
/// and the team's usage rows; the collectors write them again under the new key.
pub fn rotate(ctx: &TeamContext<'_>, detail: &TeamDetail) -> TeamResult<i64> {
    let key = SyncKey::generate();
    let epoch = detail.epoch + 1;
    let wrapped = wrap_for(&key, wrappable(detail).into_iter())?;
    ctx.server.put_keys(&detail.team_id, epoch, &wrapped)?;
    remember(ctx, &detail.team_id, epoch, &key)?;
    Ok(epoch)
}

/// As an admin: make epoch 1 for a new team, or wrap the current key for active members who lack
/// it. An admin who does not hold the current key (never given one) starts a new epoch instead.
pub fn admin_sync(ctx: &TeamContext<'_>, detail: &TeamDetail) -> TeamResult<()> {
    if !detail.is_admin() {
        return Ok(());
    }
    if detail.epoch == 0 {
        rotate(ctx, detail)?;
        return Ok(());
    }
    let missing: Vec<&Member> = wrappable(detail)
        .into_iter()
        .filter(|m| !m.has_key)
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let held = fetch(ctx, &detail.team_id).ok().flatten();
    let Some(key) = held.filter(|_| {
        held_epoch(ctx.vault, ctx.user, ctx.project, &detail.team_id) == Some(detail.epoch)
    }) else {
        rotate(ctx, detail)?;
        return Ok(());
    };
    let wrapped = wrap_for(&key, missing.into_iter())?;
    ctx.server.put_keys(&detail.team_id, detail.epoch, &wrapped)
}
