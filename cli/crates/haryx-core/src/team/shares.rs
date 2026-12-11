//! An admin's shares: one token account, encrypted to each member who gets it
//! (`docs/team-share-plan.md`, "Shares"). The admin always keeps a copy addressed to themself, so
//! any of their machines can list, extend, rotate and unshare it without asking anyone.

use std::collections::BTreeSet;

use rand::RngCore as _;
use serde::{Deserialize, Serialize};

use super::{
    Member, ShareRow, TeamContext, TeamDetail, TeamError, TeamResult, keys, resolve_member,
};
use crate::credentials::looks_like_api_key;
use crate::sync::SyncError;
use crate::sync::crypto::{SyncKey, seal_to};
use crate::sync::sources::slot_token;

pub const SCOPE_ALL: &str = "all";
pub const SCOPE_MEMBERS: &str = "members";
pub const KIND_SETUP_TOKEN: &str = "setup-token";
pub const KIND_API_KEY: &str = "api-key";

/// The plaintext of one member's share row (contract "Crypto").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareBody {
    pub v: u32,
    pub team_id: String,
    pub share_id: String,
    pub kind: String,
    pub email: String,
    pub org: Option<String>,
    pub token: String,
    pub alias: Option<String>,
    pub shared_by: String,
    pub scope: String,
    pub rotated_at: String,
}

impl ShareBody {
    pub fn is_api_key(&self) -> bool {
        self.kind == KIND_API_KEY
    }

    /// Whether the body is one this HaryX can use for `team`/`share`.
    pub fn is_valid_for(&self, team: &str, share: &str) -> bool {
        self.v == 1
            && self.team_id == team
            && self.share_id == share
            && (self.kind == KIND_SETUP_TOKEN || self.kind == KIND_API_KEY)
            && !self.token.trim().is_empty()
            && !self.email.trim().is_empty()
    }

    fn seal_for(&self, recipient: &str) -> TeamResult<String> {
        let plain = serde_json::to_vec(self).map_err(|e| SyncError::Local(e.to_string()))?;
        Ok(seal_to(recipient, &plain)?)
    }
}

/// The plaintext of a share's label (`docs/team-shares-web-plan.md`): what the web Team page
/// shows of a share. Sealed to the team key, so every active member can read it; never a token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareLabel {
    pub v: u32,
    pub share_id: String,
    pub kind: String,
    pub email: String,
    pub org: Option<String>,
    pub alias: Option<String>,
    pub shared_by: String,
}

impl ShareLabel {
    pub fn of(body: &ShareBody) -> Self {
        ShareLabel {
            v: 1,
            share_id: body.share_id.clone(),
            kind: body.kind.clone(),
            email: body.email.clone(),
            org: body.org.clone(),
            alias: body.alias.clone(),
            shared_by: body.shared_by.clone(),
        }
    }

    /// Base64 age ciphertext to `team_key`'s recipient.
    pub fn seal(&self, team_key: &SyncKey) -> TeamResult<String> {
        let plain = serde_json::to_vec(self).map_err(|e| SyncError::Local(e.to_string()))?;
        Ok(seal_to(&team_key.recipient(), &plain)?)
    }

    /// Open a label with the team key; `None` when it does not open or is not a label.
    pub fn open(team_key: &SyncKey, label: &str) -> Option<ShareLabel> {
        serde_json::from_slice(&team_key.open(label)?).ok()
    }
}

/// The team key this machine holds for `team` at the current epoch, fetched if need be.
fn team_key(ctx: &TeamContext<'_>, team: &str) -> TeamResult<Option<(SyncKey, i64)>> {
    let Some(key) = keys::fetch(ctx, team)? else {
        return Ok(None);
    };
    Ok(keys::held_epoch(ctx.vault, ctx.user, ctx.project, team).map(|epoch| (key, epoch)))
}

/// Write `body`'s label. No team key yet: nothing; the admin's next sync labels it.
fn put_label(ctx: &TeamContext<'_>, team: &str, body: &ShareBody) -> TeamResult<()> {
    let Some((key, epoch)) = team_key(ctx, team)? else {
        return Ok(());
    };
    let sealed = ShareLabel::of(body).seal(&key)?;
    ctx.server
        .put_share_label(team, &body.share_id, epoch, &sealed)
}

/// As an admin: label the shares this admin holds a copy of whose label is missing or sealed to
/// an older team key (a new epoch wipes every label, and shares from before labels have none).
/// Returns how many were written. A server from before labels answers 404: nothing to do.
pub fn label_missing(ctx: &TeamContext<'_>, detail: &TeamDetail) -> TeamResult<usize> {
    if !detail.is_admin() {
        return Ok(0);
    }
    let team = &detail.team_id;
    let Some((key, epoch)) = team_key(ctx, team)? else {
        return Ok(0);
    };
    let labels = match ctx.server.share_labels(team) {
        Ok(labels) => labels,
        Err(TeamError::Api { code, .. }) if code == "not_found" || code == "http_404" => {
            return Ok(0);
        }
        Err(err) => return Err(err),
    };
    let current: BTreeSet<String> = labels
        .into_iter()
        .filter(|l| l.epoch == epoch)
        .map(|l| l.share_id)
        .collect();
    let mut written = 0;
    for share in admin_shares(ctx, team)? {
        if current.contains(&share.body.share_id) {
            continue;
        }
        let sealed = ShareLabel::of(&share.body).seal(&key)?;
        ctx.server
            .put_share_label(team, &share.body.share_id, epoch, &sealed)?;
        written += 1;
    }
    Ok(written)
}

/// Open a share row's body with `key`; `None` when it does not open or is not a share body.
pub fn open_body(key: &SyncKey, body: &str) -> Option<ShareBody> {
    serde_json::from_slice(&key.open(body)?).ok()
}

/// One of the admin's shares, from their own copy.
#[derive(Debug, Clone, PartialEq)]
pub struct AdminShare {
    pub body: ShareBody,
    /// Every member holding a row of it, the admin included.
    pub members: Vec<String>,
}

/// The shares of `team` as the caller's own copies show them. For a member, the shares they
/// hold, each with themself as its only member (the server lists a member only their own rows).
pub fn admin_shares(ctx: &TeamContext<'_>, team: &str) -> TeamResult<Vec<AdminShare>> {
    let rows = ctx.server.shares(team)?;
    Ok(from_rows(ctx.key, ctx.user, team, &rows))
}

fn from_rows(key: &SyncKey, me: &str, team: &str, rows: &[ShareRow]) -> Vec<AdminShare> {
    rows.iter()
        .filter(|r| r.member_id == me)
        .filter_map(|r| {
            let body = open_body(key, r.body.as_deref()?)?;
            body.is_valid_for(team, &r.share_id).then(|| AdminShare {
                members: rows
                    .iter()
                    .filter(|x| x.share_id == r.share_id)
                    .map(|x| x.member_id.clone())
                    .collect(),
                body,
            })
        })
        .collect()
}

/// What `team share` and `team rotate` answer: `{shareId, members}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    pub share_id: String,
    pub members: Vec<String>,
}

fn require_admin(detail: &TeamDetail) -> TeamResult<()> {
    if detail.is_admin() {
        Ok(())
    } else {
        Err(TeamError::NotAdmin)
    }
}

fn now_rfc3339() -> String {
    jiff::Timestamp::now()
        .round(jiff::Unit::Second)
        .map_or_else(|_| jiff::Timestamp::now().to_string(), |t| t.to_string())
}

/// A random UUID (v4), the id of a new share.
fn new_share_id() -> String {
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// A local token account to share: its slot, email, org, kind, token and alias.
struct Source {
    num: String,
    email: String,
    org: String,
    kind: &'static str,
    token: String,
    alias: Option<String>,
}

fn source(ctx: &TeamContext<'_>, account: &str) -> TeamResult<Source> {
    let sw = ctx.switcher;
    let (num, email, org) = sw
        .resolve_account(account)
        .map_err(|e| TeamError::NotFound(e.to_string()))?;
    if let Some(mark) = sw.shared_mark(&num) {
        return Err(TeamError::SharedReadOnly(format!(
            "Account-{num} ({email}) is shared with you by {} in team {}; only its owner can \
             share it",
            mark.shared_by, mark.team_name
        )));
    }
    let Some(token) = slot_token(sw, &num, &email) else {
        return Err(TeamError::NotTokenAccount(format!(
            "Account-{num} ({email}) signs in through the browser. Only setup tokens and Console \
             API keys can be shared: a browser sign-in's token refreshes and would sign the \
             owner out. Add one with '{} add-token'",
            crate::AI_PROG
        )));
    };
    let kind = if looks_like_api_key(Some(&token)) {
        KIND_API_KEY
    } else {
        KIND_SETUP_TOKEN
    };
    let alias = sw
        .get_sequence_data()
        .ok()
        .flatten()
        .and_then(|d| {
            d.get("accounts")?
                .get(&num)?
                .get("alias")?
                .as_str()
                .map(str::to_owned)
        })
        .filter(|a| !a.is_empty());
    Ok(Source {
        num,
        email,
        org,
        kind,
        token,
        alias,
    })
}

/// The members `to` names, active and with a recipient; all active ones when `to` is empty.
fn targets<'d>(detail: &'d TeamDetail, to: &[String]) -> TeamResult<Vec<&'d Member>> {
    if to.is_empty() {
        return Ok(detail
            .active_members()
            .filter(|m| m.recipient.is_some())
            .collect());
    }
    to.iter()
        .map(|wanted| {
            let m = resolve_member(&detail.members, wanted)?;
            if !m.is_active() {
                return Err(TeamError::Invalid(format!(
                    "{} has not been approved yet; run '{} team approve {}' first",
                    m.label,
                    crate::PROG,
                    m.label
                )));
            }
            if m.recipient.is_none() {
                return Err(TeamError::Invalid(format!(
                    "{} has not set up sync yet, so nothing can be encrypted to them",
                    m.label
                )));
            }
            Ok(m)
        })
        .collect()
}

fn my_label(detail: &TeamDetail, me: &str) -> String {
    detail
        .members
        .iter()
        .find(|m| m.user_id == me)
        .map_or_else(|| me.to_owned(), |m| m.label.clone())
}

fn write_rows(
    ctx: &TeamContext<'_>,
    detail: &TeamDetail,
    body: &ShareBody,
    to: &[&Member],
) -> TeamResult<()> {
    for m in to {
        let recipient = m.recipient.as_deref().unwrap_or_default();
        let sealed = body.seal_for(recipient)?;
        ctx.server.put_share(
            &detail.team_id,
            &body.share_id,
            &m.user_id,
            &body.scope,
            &sealed,
        )?;
    }
    // Every share, scope change, rotate and fan-out lands here: keep the label current. A label
    // that fails is only a name the web can't show yet; the admin's next sync tries again.
    if !to.is_empty()
        && let Err(err) = put_label(ctx, &detail.team_id, body)
    {
        log::warn!(
            "team {}: could not name share {}: {err}",
            detail.name,
            body.share_id
        );
    }
    Ok(())
}

/// `team share <account> [--to member…]`. Sharing an account already shared in the team extends
/// that share.
pub fn share(
    ctx: &TeamContext<'_>,
    detail: &TeamDetail,
    account: &str,
    to: &[String],
) -> TeamResult<Shared> {
    require_admin(detail)?;
    let src = source(ctx, account)?;
    let me = detail
        .members
        .iter()
        .find(|m| m.user_id == ctx.user && m.recipient.is_some())
        .ok_or_else(|| {
            TeamError::Invalid(format!(
                "Run '{} sync' once so the team has your recipient, then share",
                crate::PROG
            ))
        })?;
    let existing = admin_shares(ctx, &detail.team_id)?
        .into_iter()
        .find(|s| s.body.email.eq_ignore_ascii_case(&src.email));
    let scope = match &existing {
        _ if to.is_empty() => SCOPE_ALL,
        Some(s) if s.body.scope == SCOPE_ALL => SCOPE_ALL,
        _ => SCOPE_MEMBERS,
    };
    let mut recipients = targets(detail, if scope == SCOPE_ALL { &[] } else { to })?;
    if let Some(s) = &existing {
        recipients.extend(
            detail
                .active_members()
                .filter(|m| s.members.contains(&m.user_id)),
        );
    }
    recipients.push(me);
    let mut seen = BTreeSet::new();
    recipients.retain(|m| seen.insert(m.user_id.clone()));
    let body = ShareBody {
        v: 1,
        team_id: detail.team_id.clone(),
        share_id: existing
            .as_ref()
            .map_or_else(new_share_id, |s| s.body.share_id.clone()),
        kind: src.kind.to_owned(),
        email: src.email.clone(),
        org: Some(src.org.clone()).filter(|o| !o.is_empty()),
        token: src.token,
        alias: src.alias,
        shared_by: my_label(detail, ctx.user),
        scope: scope.to_owned(),
        rotated_at: now_rfc3339(),
    };
    write_rows(ctx, detail, &body, &recipients)?;
    ctx.switcher
        .set_team_scope(&src.num, Some(&detail.team_id))
        .map_err(|e| SyncError::Local(e.to_string()))?;
    Ok(Shared {
        share_id: body.share_id,
        members: recipients.iter().map(|m| m.user_id.clone()).collect(),
    })
}

fn find_share(ctx: &TeamContext<'_>, detail: &TeamDetail, account: &str) -> TeamResult<AdminShare> {
    let shares = admin_shares(ctx, &detail.team_id)?;
    let by_email = |email: &str| {
        shares
            .iter()
            .find(|s| s.body.email.eq_ignore_ascii_case(email.trim()))
            .cloned()
    };
    if let Some(found) = by_email(account) {
        return Ok(found);
    }
    let email = ctx
        .switcher
        .resolve_account(account)
        .map(|(_, email, _)| email)
        .map_err(|e| TeamError::NotFound(e.to_string()))?;
    by_email(&email).ok_or_else(|| {
        TeamError::NotFound(format!("{email} is not shared in team {}", detail.name))
    })
}

/// `team unshare <account> [--from member]`: delete the share, or one member's row of it. A share
/// to everyone narrowed to fewer members becomes a share to the rest.
pub fn unshare(
    ctx: &TeamContext<'_>,
    detail: &TeamDetail,
    account: &str,
    from: Option<&str>,
) -> TeamResult<()> {
    require_admin(detail)?;
    let found = find_share(ctx, detail, account)?;
    let team = &detail.team_id;
    let share = &found.body.share_id;
    let Some(from) = from else {
        ctx.server.delete_share(team, share)?;
        clear_scope(ctx, &found.body.email);
        return Ok(());
    };
    let member = resolve_member(&detail.members, from)?;
    ctx.server.delete_share_row(team, share, &member.user_id)?;
    if found.body.scope == SCOPE_ALL {
        let body = ShareBody {
            scope: SCOPE_MEMBERS.to_owned(),
            ..found.body.clone()
        };
        let rest: Vec<&Member> = detail
            .active_members()
            .filter(|m| m.user_id != member.user_id && found.members.contains(&m.user_id))
            .filter(|m| m.recipient.is_some())
            .collect();
        write_rows(ctx, detail, &body, &rest)?;
    }
    Ok(())
}

/// The own slot of `email` is no longer shared in a team: its usage goes back to the user's rows.
fn clear_scope(ctx: &TeamContext<'_>, email: &str) {
    for (num, _) in ctx.switcher.team_scoped_slots() {
        let same = ctx
            .switcher
            .account_email(&num)
            .is_ok_and(|e| e.eq_ignore_ascii_case(email));
        if same && let Err(err) = ctx.switcher.set_team_scope(&num, None) {
            log::warn!("could not clear the team mark of Account-{num}: {err}");
        }
    }
}

/// `team rotate <account>`: encrypt the account's current token (from this machine's slot) to
/// every current holder again, replacing the old one in their slots on their next sync.
pub fn rotate(ctx: &TeamContext<'_>, detail: &TeamDetail, account: &str) -> TeamResult<Shared> {
    require_admin(detail)?;
    let found = find_share(ctx, detail, account)?;
    let src = source(ctx, &found.body.email)?;
    let body = ShareBody {
        token: src.token,
        kind: src.kind.to_owned(),
        rotated_at: now_rfc3339(),
        ..found.body.clone()
    };
    let holders: Vec<&Member> = detail
        .active_members()
        .filter(|m| found.members.contains(&m.user_id) && m.recipient.is_some())
        .collect();
    write_rows(ctx, detail, &body, &holders)?;
    Ok(Shared {
        share_id: body.share_id,
        members: holders.iter().map(|m| m.user_id.clone()).collect(),
    })
}

/// On an admin's sync: every share to everyone reaches the active members who lack a row (approved
/// since). Returns how many rows were written.
pub fn fan_out(ctx: &TeamContext<'_>, detail: &TeamDetail) -> TeamResult<usize> {
    if !detail.is_admin() {
        return Ok(0);
    }
    let mut written = 0;
    for share in admin_shares(ctx, &detail.team_id)? {
        if share.body.scope != SCOPE_ALL {
            continue;
        }
        let missing: Vec<&Member> = detail
            .active_members()
            .filter(|m| m.recipient.is_some() && !share.members.contains(&m.user_id))
            .collect();
        write_rows(ctx, detail, &share.body, &missing)?;
        written += missing.len();
    }
    Ok(written)
}

/// The `shares` of `team show --json`: `{shareId, email, kind, scope, members}` from the caller's
/// own copies (for a member, the shares they hold, `members` being just themself).
pub fn show_json(shares: &[AdminShare]) -> serde_json::Value {
    serde_json::Value::Array(
        shares
            .iter()
            .map(|s| {
                serde_json::json!({
                    "shareId": s.body.share_id,
                    "email": s.body.email,
                    "kind": s.body.kind,
                    "scope": s.body.scope,
                    "members": s.members,
                })
            })
            .collect(),
    )
}
