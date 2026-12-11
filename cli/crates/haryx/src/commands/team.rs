//! `haryx team …`: the command side of [`haryx_core::team`] (`docs/team-share-plan.md`).
//!
//! `--json` shapes: `packages/contracts/haryx/team-list.json` and `team-show.json`, the API's own
//! answers for create/invite/join, `{"ok":true}` for the rest; errors are
//! `{"ok":false,"code","message"}` with the contract's codes ([`TeamError::code`]).

use haryx_core::account::{Backend, SessionStore};
use haryx_core::printer::{accent, dimmed, warning};
use haryx_core::switcher::Switcher;
use haryx_core::sync::SyncError;
use haryx_core::sync::crypto::SyncKey;
use haryx_core::sync::remote::Api;
use haryx_core::team::{
    self, HttpTeams, InviteRequest, Joining, TeamContext, TeamDetail, TeamError, TeamReport,
    TeamResult, TeamServer, keys, shares,
};
use serde_json::{Value, json};

use super::{CommandError, guard};
use crate::cli::{TeamAction, TeamVerb};

pub fn run(action: &TeamAction, debug: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    with_session(action, debug).map_err(|err| failure(&err, action.json))
}

fn failure(err: &TeamError, json: bool) -> CommandError {
    if json {
        println!(
            "{}",
            json!({"ok": false, "code": err.code(), "message": err.to_string()})
        );
        return CommandError::silent(1);
    }
    CommandError {
        message: format!("Error: {err}"),
        exit_code: 1,
    }
}

fn local(err: impl std::fmt::Display) -> TeamError {
    TeamError::Sync(SyncError::Local(err.to_string()))
}

fn with_session(action: &TeamAction, debug: bool) -> TeamResult<()> {
    let switcher = Switcher::from_process(debug).map_err(local)?;
    let root = switcher.backup_dir().to_path_buf();
    let store = SessionStore::for_store(&root);
    let backend = Backend::from_env();
    let session = super::sync::session(&store, &backend)?;
    let api = Api::new(&backend, &store, &session.access_token);
    let server = HttpTeams::new(api);
    let key = haryx_core::sync::unlocked_key(store.vault(), &session.user.id, backend.issuer())?;
    let session_ctx = Session {
        root: &root,
        switcher: &switcher,
        store: &store,
        server: &server,
        key: key.as_ref(),
        user: &session.user.id,
        project: backend.issuer(),
    };
    dispatch(&session_ctx, action)
}

/// The signed-in user, and this machine's sync key when sync is unlocked here.
struct Session<'a> {
    root: &'a std::path::Path,
    switcher: &'a Switcher,
    store: &'a SessionStore,
    server: &'a dyn TeamServer,
    key: Option<&'a SyncKey>,
    user: &'a str,
    project: &'a str,
}

impl<'a> Session<'a> {
    /// The core's context; the commands that encrypt or decrypt need sync unlocked here.
    fn ctx(&self) -> TeamResult<TeamContext<'a>> {
        let key = self.key.ok_or(TeamError::Sync(SyncError::Locked))?;
        let ctx = TeamContext {
            root: self.root,
            switcher: self.switcher,
            vault: self.store.vault(),
            server: self.server,
            key,
            user: self.user,
            project: self.project,
        };
        // The server refuses `join` and every share to a user without a recipient.
        keys::publish_recipient(&ctx)?;
        Ok(ctx)
    }

    /// The team `--team` names (or the only one), in full.
    fn team(&self, wanted: Option<&str>) -> TeamResult<TeamDetail> {
        let summary = team::resolve_team(&self.server.list()?, wanted)?;
        self.server.show(&summary.team_id)
    }
}

fn dispatch(s: &Session<'_>, action: &TeamAction) -> TeamResult<()> {
    let json = action.json;
    let wanted = action.team.as_deref();
    match &action.verb {
        TeamVerb::List => list(s, json),
        TeamVerb::Show => show(s, wanted, json),
        TeamVerb::Create { name, label } => {
            let ctx = s.ctx()?;
            let detail = s.server.create(name, label)?;
            keys::admin_sync(&ctx, &detail)?;
            let detail = s.server.show(&detail.team_id)?;
            answer(json, &to_json(&detail), || {
                println!("{} {}", accent("Created team"), detail.name);
                println!(
                    "{}",
                    dimmed("  Invite people with 'haryx team invite', then approve them.")
                );
            })
        }
        TeamVerb::Invite { email, days, uses } => {
            let detail = s.team(wanted)?;
            let req = InviteRequest {
                email: email.clone(),
                days: *days,
                uses: *uses,
            };
            let out = s.server.invite(&detail.team_id, &req)?;
            answer(json, &out, || print_invite(&out))
        }
        TeamVerb::Revoke { invite } => {
            let detail = s.team(wanted)?;
            s.server.revoke(&detail.team_id, invite)?;
            ok(json, "Invite revoked.")
        }
        TeamVerb::Join { code, label } => {
            s.ctx()?;
            let out = s.server.join(&joining(code), label)?;
            answer(json, &out, || {
                println!(
                    "{} {}",
                    accent("Asked to join"),
                    out["name"].as_str().unwrap_or_default()
                );
                println!(
                    "{}",
                    dimmed(&format!(
                        "  An admin approves you after checking your fingerprint: {}",
                        s.key.map(SyncKey::fingerprint).unwrap_or_default()
                    ))
                );
            })
        }
        TeamVerb::Approve { member } => {
            let ctx = s.ctx()?;
            let detail = s.team(wanted)?;
            let user = team::resolve_member(&detail.members, member)?
                .user_id
                .clone();
            s.server.approve(&detail.team_id, &user)?;
            // Wrap the team key and fan the `all` shares out to them now.
            let fresh = s.server.show(&detail.team_id)?;
            keys::admin_sync(&ctx, &fresh)?;
            shares::fan_out(&ctx, &fresh)?;
            ok(json, "Approved.")
        }
        TeamVerb::Remove { member } => {
            let ctx = s.ctx()?;
            let detail = s.team(wanted)?;
            let user = team::resolve_member(&detail.members, member)?
                .user_id
                .clone();
            team::remove_member(&ctx, &detail, &user)?;
            ok(
                json,
                "Removed. Their shared slots disappear on their next sync; a token they held could \
                 have been copied, so rotate it at the source if that matters.",
            )
        }
        TeamVerb::Role { member, role } => {
            let detail = s.team(wanted)?;
            let user = team::resolve_member(&detail.members, member)?
                .user_id
                .clone();
            s.server.set_role(&detail.team_id, &user, role)?;
            ok(json, "Role changed.")
        }
        TeamVerb::Leave => {
            let detail = s.team(wanted)?;
            match s.ctx() {
                Ok(ctx) => team::remove_member(&ctx, &detail, s.user)?,
                Err(TeamError::Sync(SyncError::Locked)) => {
                    s.server.remove_member(&detail.team_id, s.user)?
                }
                Err(err) => return Err(err),
            }
            ok(
                json,
                "Left the team. Its shared slots disappear here on the next 'haryx sync'.",
            )
        }
        TeamVerb::Rename { name } => {
            let detail = s.team(wanted)?;
            s.server.rename(&detail.team_id, name)?;
            ok(json, "Renamed.")
        }
        TeamVerb::Delete { yes } => {
            let detail = s.team(wanted)?;
            if !yes && !json && !confirm(&detail.name) {
                return Err(TeamError::Invalid("Not deleted.".into()));
            }
            s.server.delete(&detail.team_id)?;
            ok(json, "Team deleted.")
        }
        TeamVerb::Share { account, to } => {
            let ctx = s.ctx()?;
            let detail = s.team(wanted)?;
            let shared = shares::share(&ctx, &detail, account, to)?;
            let out = json!({"shareId": shared.share_id, "members": shared.members});
            answer(json, &out, || {
                println!(
                    "{} {account} with {} member(s) of {}.",
                    accent("Shared"),
                    shared.members.len(),
                    detail.name
                );
                println!(
                    "{}",
                    dimmed("  It reaches each of their machines on its next 'haryx sync'.")
                );
            })
        }
        TeamVerb::Unshare { account, from } => {
            let ctx = s.ctx()?;
            let detail = s.team(wanted)?;
            shares::unshare(&ctx, &detail, account, from.as_deref())?;
            ok(
                json,
                "Unshared. The slot disappears on their next sync; a member who held the token \
                 could have copied it, so rotate it at the source if that matters.",
            )
        }
        TeamVerb::Rotate { account } => {
            let ctx = s.ctx()?;
            let detail = s.team(wanted)?;
            let shared = shares::rotate(&ctx, &detail, account)?;
            let out = json!({"shareId": shared.share_id, "members": shared.members});
            answer(json, &out, || {
                println!(
                    "{} the token of {account} for {} member(s).",
                    accent("Re-sent"),
                    shared.members.len()
                );
            })
        }
    }
}

fn list(s: &Session<'_>, json: bool) -> TeamResult<()> {
    let list = s.server.list()?;
    let fingerprint = s.key.map(SyncKey::fingerprint);
    let out = team::list_json(&list, fingerprint.as_deref());
    answer(json, &out, || {
        match &fingerprint {
            Some(f) => println!("Your fingerprint: {}", accent(f)),
            None => println!(
                "{}",
                dimmed("Sync is locked here: run 'haryx sync unlock' to use teams.")
            ),
        }
        if list.teams.is_empty() {
            println!(
                "{}",
                dimmed("No teams. Create one with 'haryx team create'.")
            );
        }
        for t in &list.teams {
            println!(
                "  {}  {} ({}, {}, {} member(s))",
                t.team_id, t.name, t.role, t.status, t.member_count
            );
        }
        for i in &list.invites {
            println!(
                "  Invited to {} by {} until {}: 'haryx team join {}'",
                i.team_name, i.invited_by, i.expires_at, i.invite_id
            );
        }
    })
}

fn show(s: &Session<'_>, wanted: Option<&str>, json: bool) -> TeamResult<()> {
    let detail = s.team(wanted)?;
    // An admin's own copies list every share; a member's list the shares they hold.
    let held = match s.ctx() {
        Ok(ctx) => shares::admin_shares(&ctx, &detail.team_id)?,
        Err(_) => Vec::new(),
    };
    let out = team::show_json(&detail, s.user, &held);
    answer(json, &out, || {
        println!(
            "{} ({}, epoch {})",
            accent(&detail.name),
            detail.role,
            detail.epoch
        );
        for m in &detail.members {
            let me = if m.user_id == s.user { " (you)" } else { "" };
            println!(
                "  {}  {}{me}  {} {}  {}",
                &m.user_id[..m.user_id.len().min(8)],
                m.label,
                m.role,
                m.status,
                m.fingerprint.as_deref().unwrap_or("no fingerprint yet")
            );
        }
        for i in &detail.invites {
            println!(
                "  Invite {}  {}  until {}  ({}/{} used)",
                i.invite_id,
                i.email.as_deref().unwrap_or("link"),
                i.expires_at,
                i.uses,
                i.max_uses
            );
        }
        for sh in &held {
            if !detail.is_admin() {
                println!(
                    "  Shared with you: {} ({}) by {}",
                    sh.body.email, sh.body.kind, sh.body.shared_by
                );
                continue;
            }
            println!(
                "  Shares {} ({}, {}) with {} member(s)",
                sh.body.email,
                sh.body.kind,
                sh.body.scope,
                sh.members.len()
            );
        }
    })
}

fn to_json(detail: &TeamDetail) -> Value {
    serde_json::to_value(detail).unwrap_or(Value::Null)
}

/// A code, an invite link (`…/join/<code>` or `…?invite=<id>`), or an email invite's id.
fn joining(text: &str) -> Joining {
    let text = text.trim();
    if let Some((_, id)) = text.split_once("invite=") {
        return Joining::Invite(id.split('&').next().unwrap_or_default().to_owned());
    }
    if let Some((_, code)) = text.rsplit_once("/join/") {
        return Joining::Code(code.split(['?', '#']).next().unwrap_or_default().to_owned());
    }
    let is_uuid = text.len() == 36 && text.bytes().filter(|b| *b == b'-').count() == 4;
    if is_uuid {
        Joining::Invite(text.to_lowercase())
    } else {
        Joining::Code(text.to_owned())
    }
}

fn print_invite(out: &Value) {
    let field = |k: &str| out[k].as_str().unwrap_or_default().to_owned();
    println!("{} {}", accent("Invite link:"), field("link"));
    if out["emailed"].as_bool() == Some(true) {
        println!("{}", dimmed("  Sent by email."));
    }
    if !field("expiresAt").is_empty() {
        println!(
            "{}",
            dimmed(&format!("  Valid until {}.", field("expiresAt")))
        );
    }
}

fn confirm(name: &str) -> bool {
    haryx_core::switcher::prompt(&format!("Delete the team {name} for everyone? [y/N] "))
        .is_some_and(|a| a.trim().eq_ignore_ascii_case("y"))
}

fn answer(json: bool, out: &Value, human: impl FnOnce()) -> TeamResult<()> {
    if json {
        println!("{out}");
    } else {
        human();
    }
    Ok(())
}

fn ok(json: bool, message: &str) -> TeamResult<()> {
    answer(json, &json!({"ok": true}), || println!("{message}"))
}

/// The team part of `haryx sync`'s human report.
pub(super) fn print_sync_report(report: &TeamReport) {
    if report.added + report.removed + report.updated > 0 {
        println!(
            "Team shares: {} added, {} updated, {} removed.",
            report.added, report.updated, report.removed
        );
    }
    for w in &report.warnings {
        warning(&format!("  Team: {w}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_takes_a_code_a_link_or_an_invite_id() {
        assert_eq!(joining("Ab3dEf"), Joining::Code("Ab3dEf".into()));
        assert_eq!(
            joining("https://haryx.wecoap.com/platform/join/Ab3dEf"),
            Joining::Code("Ab3dEf".into())
        );
        let id = "5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9";
        assert_eq!(joining(id), Joining::Invite(id.into()));
        assert_eq!(
            joining(&format!(
                "https://haryx.wecoap.com/platform/join?invite={id}"
            )),
            Joining::Invite(id.into())
        );
    }
}
