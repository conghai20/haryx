//! Team share: an admin shares token accounts with the members of a team
//! (`docs/team-share-plan.md`; the contract is its "Contract" section).
//!
//! - [`http`]: the HaryX API's `/me/recipient` and `/teams…`, behind [`TeamServer`] so tests use an
//!   in-memory server with the same permissions.
//! - [`keys`]: the team key, one age identity per team and epoch, wrapped to each active member's
//!   recipient; this machine keeps the ones it opened in the vault.
//! - [`shares`]: an admin's shares, encrypted per member (`share`, `unshare`, `rotate`, fan-out),
//!   and each share's label, sealed to the team key so the web can name it.
//! - [`member`]: on every machine, the shares addressed to this user become read-only slots.
//! - [`run`]: what `haryx sync` does for teams, in that order.

pub mod http;
pub mod keys;
pub mod member;
pub mod shares;

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::account::Vault;
use crate::switcher::Switcher;
use crate::sync::SyncError;
use crate::sync::crypto::SyncKey;
use crate::sync::remote::Remote;

pub use http::{HttpTeams, TeamRows};

pub type TeamResult<T> = Result<T, TeamError>;

/// A failed team operation. [`TeamError::code`] is the `--json` error code (contract "CLI").
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TeamError {
    #[error(transparent)]
    Sync(#[from] SyncError),
    #[error(
        "You are not in that team (or in no team). Run '{} team list' to see yours",
        crate::PROG
    )]
    NotInTeam,
    #[error("You are in more than one team ({0}); pick one with --team")]
    TeamAmbiguous(String),
    #[error("Only an admin of the team can do that")]
    NotAdmin,
    #[error("{0}")]
    NotTokenAccount(String),
    #[error("{0}")]
    SharedReadOnly(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    /// Any other error the API answered, with its code.
    #[error("{message}")]
    Api { code: String, message: String },
}

impl TeamError {
    pub fn code(&self) -> &str {
        match self {
            TeamError::Sync(SyncError::Locked) => "sync_locked",
            TeamError::Sync(err) => err.code(),
            TeamError::NotInTeam => "not_in_team",
            TeamError::TeamAmbiguous(_) => "team_ambiguous",
            TeamError::NotAdmin => "not_admin",
            TeamError::NotTokenAccount(_) => "not_token_account",
            TeamError::SharedReadOnly(_) => "shared_read_only",
            TeamError::NotFound(_) => "not_found",
            TeamError::Invalid(_) => "invalid",
            TeamError::Api { code, .. } => code,
        }
    }

    /// The error for an API answer `code` (`{"error": code}`).
    pub fn from_api(status: u16, code: &str) -> Self {
        match code {
            "not_member" => TeamError::NotInTeam,
            "not_admin" => TeamError::NotAdmin,
            "consent_required" => TeamError::Sync(SyncError::ConsentRequired),
            _ => TeamError::Api {
                code: code.to_owned(),
                message: api_message(status, code),
            },
        }
    }
}

fn api_message(status: u16, code: &str) -> String {
    let prog = crate::PROG;
    match code {
        "invite_invalid" => {
            "That invite is not valid: unknown, expired, used up, revoked, or for another email"
                .into()
        }
        "no_recipient" => format!("Set up sync first ('{prog} sync unlock'), then join"),
        "already_member" => "You are already in that team".into(),
        "limit" | "team_limit" => "A team or membership limit was reached".into(),
        "last_admin" => "A team needs at least one admin: make someone else admin first".into(),
        "share_limit" => "The team already has the most shares it can hold".into(),
        "version_mismatch" => "Someone changed the team at the same time; try again".into(),
        "not_found" => "Not found".into(),
        _ => format!("HTTP {status}: {code}"),
    }
}

/// One of the caller's teams (`GET /teams`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamSummary {
    pub team_id: String,
    pub name: String,
    pub role: String,
    pub status: String,
    pub epoch: i64,
    pub member_count: i64,
}

/// An open invite addressed to the caller's verified email (`GET /teams`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenInvite {
    pub invite_id: String,
    pub team_id: String,
    pub team_name: String,
    pub invited_by: String,
    pub expires_at: String,
}

/// `GET /teams`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamList {
    #[serde(default)]
    pub teams: Vec<TeamSummary>,
    #[serde(default)]
    pub invites: Vec<OpenInvite>,
}

/// One member as the team's active members see them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub user_id: String,
    pub label: String,
    pub role: String,
    pub status: String,
    pub recipient: Option<String>,
    pub fingerprint: Option<String>,
    pub joined_at: String,
    pub has_key: bool,
}

impl Member {
    pub fn is_active(&self) -> bool {
        self.status == "active"
    }
}

/// An open invite as the team's admins see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invite {
    pub invite_id: String,
    pub email: Option<String>,
    pub expires_at: String,
    pub max_uses: i64,
    pub uses: i64,
}

/// `GET /teams/{team}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamDetail {
    pub team_id: String,
    pub name: String,
    pub epoch: i64,
    pub role: String,
    pub members: Vec<Member>,
    #[serde(default)]
    pub invites: Vec<Invite>,
}

impl TeamDetail {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }

    pub fn active_members(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.is_active())
    }
}

/// One member's row of a share (`GET /teams/{team}/shares`). `body` only on the caller's rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareRow {
    pub share_id: String,
    pub member_id: String,
    pub scope: String,
    pub version: i64,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

/// A share's label (`GET /teams/{team}/share-labels`): age ciphertext of a
/// [`shares::ShareLabel`] to the team key of `epoch`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelRow {
    pub share_id: String,
    pub label: String,
    pub epoch: i64,
    pub version: i64,
    pub updated_at: String,
}

/// `team invite`'s request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InviteRequest {
    pub email: Option<String>,
    pub days: Option<u32>,
    pub uses: Option<u32>,
}

/// `team join`'s request: a code or an email invite's id, and the label the admins see.
#[derive(Debug, Clone, PartialEq)]
pub enum Joining {
    Code(String),
    Invite(String),
}

/// The HaryX API's team endpoints, as the signed-in user (contract "HTTP").
pub trait TeamServer {
    fn put_recipient(&self, recipient: &str, fingerprint: &str) -> TeamResult<()>;
    fn list(&self) -> TeamResult<TeamList>;
    fn create(&self, name: &str, label: &str) -> TeamResult<TeamDetail>;
    fn show(&self, team: &str) -> TeamResult<TeamDetail>;
    fn rename(&self, team: &str, name: &str) -> TeamResult<()>;
    fn delete(&self, team: &str) -> TeamResult<()>;
    fn invite(&self, team: &str, req: &InviteRequest) -> TeamResult<Value>;
    fn revoke(&self, team: &str, invite: &str) -> TeamResult<()>;
    fn join(&self, joining: &Joining, label: &str) -> TeamResult<Value>;
    fn approve(&self, team: &str, user: &str) -> TeamResult<()>;
    fn set_role(&self, team: &str, user: &str, role: &str) -> TeamResult<()>;
    fn remove_member(&self, team: &str, user: &str) -> TeamResult<()>;
    fn shares(&self, team: &str) -> TeamResult<Vec<ShareRow>>;
    fn put_share(
        &self,
        team: &str,
        share: &str,
        member: &str,
        scope: &str,
        body: &str,
    ) -> TeamResult<()>;
    fn delete_share(&self, team: &str, share: &str) -> TeamResult<()>;
    fn delete_share_row(&self, team: &str, share: &str, member: &str) -> TeamResult<()>;
    /// The labels of the shares this user may see (admins: all; members: the ones they hold).
    fn share_labels(&self, team: &str) -> TeamResult<Vec<LabelRow>>;
    /// Write a share's label, sealed to the team key of `epoch` (the current one, or
    /// `version_mismatch`).
    fn put_share_label(&self, team: &str, share: &str, epoch: i64, label: &str) -> TeamResult<()>;
    /// This user's wrap of the team key at the current epoch; `None` when there is none.
    fn my_key(&self, team: &str) -> TeamResult<Option<(i64, String)>>;
    fn put_keys(
        &self,
        team: &str,
        epoch: i64,
        wrapped: &BTreeMap<String, String>,
    ) -> TeamResult<()>;
    /// The team's usage rows, as a [`Remote`].
    fn rows(&self, team: &str) -> Box<dyn Remote + Send + Sync>;
}

/// What a team operation needs: the switcher, this machine's sync key and the user.
pub struct TeamContext<'a> {
    pub root: &'a Path,
    pub switcher: &'a Switcher,
    pub vault: &'a Vault,
    pub server: &'a dyn TeamServer,
    pub key: &'a SyncKey,
    /// The HaryX user id and project (issuer) this machine is signed in as.
    pub user: &'a str,
    pub project: &'a str,
}

/// `team list --json` (`team-list.json`): `{fingerprint, teams, invites}`. `fingerprint` is this
/// user's, `null` while sync is locked here.
pub fn list_json(list: &TeamList, fingerprint: Option<&str>) -> Value {
    serde_json::json!({
        "fingerprint": fingerprint,
        "teams": list.teams,
        "invites": list.invites,
    })
}

/// `team show --json` (`team-show.json`): the team as `GET /teams/{team}` has it, plus `myUserId`
/// and the `shares` from the caller's own copies.
pub fn show_json(detail: &TeamDetail, my_user: &str, shares: &[shares::AdminShare]) -> Value {
    serde_json::json!({
        "teamId": detail.team_id,
        "name": detail.name,
        "epoch": detail.epoch,
        "role": detail.role,
        "myUserId": my_user,
        "members": detail.members,
        "invites": detail.invites,
        "shares": shares::show_json(shares),
    })
}

/// Pick the team `wanted` names (teamId or exact name), or the only team when `None`.
pub fn resolve_team(list: &TeamList, wanted: Option<&str>) -> TeamResult<TeamSummary> {
    let teams: Vec<&TeamSummary> = list.teams.iter().collect();
    let Some(wanted) = wanted.map(str::trim).filter(|w| !w.is_empty()) else {
        return match teams.as_slice() {
            [] => Err(TeamError::NotInTeam),
            [one] => Ok((*one).clone()),
            many => Err(TeamError::TeamAmbiguous(
                many.iter()
                    .map(|t| t.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            )),
        };
    };
    if let Some(t) = teams
        .iter()
        .find(|t| t.team_id.eq_ignore_ascii_case(wanted))
    {
        return Ok((*t).clone());
    }
    let named: Vec<&&TeamSummary> = teams.iter().filter(|t| t.name == wanted).collect();
    match named.as_slice() {
        [one] => Ok((**one).clone()),
        [] => Err(TeamError::NotInTeam),
        _ => Err(TeamError::TeamAmbiguous(format!(
            "{} teams are named '{wanted}'; use its id",
            named.len()
        ))),
    }
}

/// The member `wanted` names: a userId, a unique userId prefix, or a label (case-insensitive).
pub fn resolve_member<'m>(members: &'m [Member], wanted: &str) -> TeamResult<&'m Member> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return Err(TeamError::Invalid("Name a member".into()));
    }
    if let Some(m) = members
        .iter()
        .find(|m| m.user_id.eq_ignore_ascii_case(wanted))
    {
        return Ok(m);
    }
    let lower = wanted.to_lowercase();
    let by_prefix: Vec<&Member> = members
        .iter()
        .filter(|m| m.user_id.to_lowercase().starts_with(&lower))
        .collect();
    let by_label: Vec<&Member> = members
        .iter()
        .filter(|m| m.label.eq_ignore_ascii_case(wanted))
        .collect();
    match (by_prefix.as_slice(), by_label.as_slice()) {
        ([one], []) | ([], [one]) => Ok(one),
        ([a], [b]) if a.user_id == b.user_id => Ok(a),
        ([], []) => Err(TeamError::NotFound(format!(
            "No member '{wanted}' in the team"
        ))),
        _ => Err(TeamError::Invalid(format!(
            "'{wanted}' matches more than one member; use more of the user id"
        ))),
    }
}

/// `team remove <member>` (as an admin) or `team leave` (`user` is this user): the server drops
/// the member's shares and key wrap. An admin then rotates the team key to the members left, so
/// the one removed can't read the team's usage rows any more (`docs/team-share-plan.md` §5).
pub fn remove_member(ctx: &TeamContext<'_>, detail: &TeamDetail, user: &str) -> TeamResult<()> {
    ctx.server.remove_member(&detail.team_id, user)?;
    if user == ctx.user {
        keys::forget_except(
            ctx,
            &keys::load(ctx.vault, ctx.user, ctx.project)
                .into_keys()
                .filter(|t| *t != detail.team_id)
                .collect::<Vec<_>>(),
        )?;
        return Ok(());
    }
    if detail.is_admin() && detail.epoch > 0 {
        let fresh = ctx.server.show(&detail.team_id)?;
        keys::rotate(ctx, &fresh)?;
        // The new epoch wiped the labels; seal them to the new key now rather than next sync.
        if let Err(err) = shares::label_missing(ctx, &fresh) {
            log::warn!("team {}: naming shares: {err}", fresh.name);
        }
    }
    Ok(())
}

/// The team step of `haryx sync`, after the user's own rows: [`run`] with this machine's sync key.
/// It never fails the sync; a failure is the report's only warning (an older server without
/// teams answers 404, which is no team at all).
pub fn sync_step(ctx: &crate::sync::Context<'_>, server: &dyn TeamServer) -> TeamReport {
    let key = match crate::sync::unlocked_key(ctx.vault, ctx.user, ctx.project) {
        Ok(Some(key)) => key,
        Ok(None) => return TeamReport::warning(TeamError::Sync(SyncError::Locked).to_string()),
        Err(err) => return TeamReport::warning(err.to_string()),
    };
    let team_ctx = TeamContext {
        root: ctx.root,
        switcher: ctx.switcher,
        vault: ctx.vault,
        server,
        key: &key,
        user: ctx.user,
        project: ctx.project,
    };
    match run(&team_ctx) {
        Ok(report) => report,
        // A server from before teams: its router has no such route.
        Err(TeamError::Api { code, .. }) if code == "http_404" => TeamReport::default(),
        Err(err) => TeamReport::warning(err.to_string()),
    }
}

/// What one sync did for teams (`sync` reports' `team`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamReport {
    /// The shares addressed to this user that opened.
    pub shares: usize,
    pub added: usize,
    pub removed: usize,
    pub updated: usize,
    /// Problems that did not stop the sync (a share that did not open, a failed fan-out).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl TeamReport {
    fn warning(text: String) -> Self {
        TeamReport {
            warnings: vec![text],
            ..TeamReport::default()
        }
    }
}

/// Everything `haryx sync` does for teams, after the user's own rows: publish the recipient when
/// it changed, then in each active team fetch the team key, and as admin keep keys and `all`
/// shares current; last, turn the shares addressed to this user into slots. A team that fails
/// is a warning; only a failure to list the teams is an error.
pub fn run(ctx: &TeamContext<'_>) -> TeamResult<TeamReport> {
    let mut report = TeamReport::default();
    keys::publish_recipient(ctx)?;
    let list = ctx.server.list()?;
    let mut opened = Vec::new();
    let mut listed = BTreeSet::new();
    let mut read = BTreeSet::new();
    for team in list.teams.iter().filter(|t| t.status == "active") {
        listed.insert(team.team_id.clone());
        match sync_team(ctx, team, &mut opened, &mut report) {
            Ok(()) => {
                read.insert(team.team_id.clone());
            }
            Err(err) => report.warnings.push(format!("team {}: {err}", team.name)),
        }
    }
    let listed_ids: Vec<String> = listed.iter().cloned().collect();
    keys::forget_except(ctx, &listed_ids)?;
    member::apply(ctx.switcher, &opened, &read, &listed, &mut report)?;
    Ok(report)
}

fn sync_team(
    ctx: &TeamContext<'_>,
    team: &TeamSummary,
    opened: &mut Vec<member::Opened>,
    report: &mut TeamReport,
) -> TeamResult<()> {
    let detail = if team.role == "admin" {
        let detail = ctx.server.show(&team.team_id)?;
        keys::admin_sync(ctx, &detail)?;
        if let Err(err) = shares::fan_out(ctx, &detail) {
            report.warnings.push(format!(
                "team {}: sharing with new members: {err}",
                team.name
            ));
        }
        Some(detail)
    } else {
        None
    };
    if let Err(err) = keys::fetch(ctx, &team.team_id) {
        report.warnings.push(format!("team {}: {err}", team.name));
    }
    if let Some(detail) = &detail
        && let Err(err) = shares::label_missing(ctx, detail)
    {
        report
            .warnings
            .push(format!("team {}: naming shares: {err}", team.name));
    }
    let rows = ctx.server.shares(&team.team_id)?;
    let name = detail
        .as_ref()
        .map_or(team.name.as_str(), |d| d.name.as_str());
    opened.extend(member::open_rows(
        ctx.key,
        ctx.user,
        &team.team_id,
        name,
        &rows,
        &mut report.warnings,
    ));
    Ok(())
}
