//! An in-memory HaryX API for teams, with the permission rules of `server/api/internal/teams`
//! that the core relies on. One [`FakeServer`], one [`FakeClient`] per signed-in user.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::{
    Invite, InviteRequest, Joining, LabelRow, Member, OpenInvite, ShareRow, TeamDetail, TeamError,
    TeamList, TeamResult, TeamServer, TeamSummary,
};
use crate::sync::SyncError;
use crate::sync::remote::{Listing, Memory, Remote, Row};

const T0: &str = "2026-12-03T08:00:00Z";

#[derive(Debug, Clone)]
struct FMember {
    user: String,
    label: String,
    role: String,
    status: String,
}

#[derive(Debug, Clone)]
struct FInvite {
    id: String,
    code: String,
    email: Option<String>,
    uses: i64,
    max: i64,
}

#[derive(Debug, Clone)]
struct FTeam {
    name: String,
    epoch: i64,
    members: Vec<FMember>,
    invites: Vec<FInvite>,
}

#[derive(Debug, Clone)]
struct FShare {
    team: String,
    share: String,
    member: String,
    scope: String,
    body: String,
    version: i64,
}

#[derive(Default)]
struct State {
    recipients: BTreeMap<String, (String, String)>,
    emails: BTreeMap<String, String>,
    teams: BTreeMap<String, FTeam>,
    shares: Vec<FShare>,
    keys: BTreeMap<(String, String), (i64, String)>,
    /// (team, share) → (epoch, label, version).
    labels: BTreeMap<(String, String), (i64, String, i64)>,
    rows: BTreeMap<String, Arc<Memory>>,
    next: u64,
    /// Every request, as `METHOD path`.
    log: Vec<String>,
}

impl State {
    fn id(&mut self) -> String {
        self.next += 1;
        format!("00000000-0000-4000-8000-{:012x}", self.next)
    }

    fn team(&self, team: &str) -> TeamResult<&FTeam> {
        self.teams.get(team).ok_or(TeamError::NotInTeam)
    }

    fn member(&self, team: &str, user: &str) -> Option<&FMember> {
        self.teams
            .get(team)?
            .members
            .iter()
            .find(|m| m.user == user)
    }

    fn active(&self, team: &str, user: &str) -> TeamResult<&FMember> {
        self.member(team, user)
            .filter(|m| m.status == "active")
            .ok_or(TeamError::NotInTeam)
    }

    fn admin(&self, team: &str, user: &str) -> TeamResult<()> {
        if self.active(team, user)?.role == "admin" {
            Ok(())
        } else {
            Err(TeamError::NotAdmin)
        }
    }

    fn drop_member_data(&mut self, team: &str, user: &str) {
        self.shares
            .retain(|s| !(s.team == team && s.member == user));
        self.keys.remove(&(team.to_owned(), user.to_owned()));
    }
}

fn api(code: &str) -> TeamError {
    TeamError::from_api(400, code)
}

/// The server.
#[derive(Default)]
pub struct FakeServer {
    st: Mutex<State>,
}

impl FakeServer {
    pub fn new() -> Arc<Self> {
        Arc::new(FakeServer::default())
    }

    /// A client signed in as `user`, whose verified email is `email`.
    pub fn client(self: &Arc<Self>, user: &str, email: &str) -> FakeClient {
        self.st
            .lock()
            .unwrap()
            .emails
            .insert(user.to_owned(), email.to_owned());
        FakeClient {
            server: Arc::clone(self),
            user: user.to_owned(),
        }
    }

    pub fn requests(&self) -> Vec<String> {
        self.st.lock().unwrap().log.clone()
    }

    pub fn share_rows(&self) -> usize {
        self.st.lock().unwrap().shares.len()
    }

    /// Replace one member's share bodies of `team` (a row sealed to someone else).
    pub fn tamper_bodies(&self, team: &str, member: &str, body: &str) {
        for s in self.st.lock().unwrap().shares.iter_mut() {
            if s.team == team && s.member == member {
                s.body = body.to_owned();
            }
        }
    }

    /// `team`'s labels as stored: share → (epoch, label).
    pub fn labels(&self, team: &str) -> BTreeMap<String, (i64, String)> {
        self.st
            .lock()
            .unwrap()
            .labels
            .iter()
            .filter(|((t, _), _)| t == team)
            .map(|((_, s), (e, l, _))| (s.clone(), (*e, l.clone())))
            .collect()
    }

    pub fn epoch(&self, team: &str) -> i64 {
        self.st.lock().unwrap().teams[team].epoch
    }
}

/// One signed-in user's view of the server.
pub struct FakeClient {
    server: Arc<FakeServer>,
    pub user: String,
}

impl FakeClient {
    fn with<T>(
        &self,
        what: &str,
        f: impl FnOnce(&mut State, &str) -> TeamResult<T>,
    ) -> TeamResult<T> {
        let mut st = self.server.st.lock().unwrap();
        st.log.push(what.to_owned());
        f(&mut st, &self.user)
    }
}

fn detail(st: &State, team: &str, user: &str) -> TeamResult<TeamDetail> {
    let me = st.active(team, user)?;
    let t = st.team(team)?;
    Ok(TeamDetail {
        team_id: team.to_owned(),
        name: t.name.clone(),
        epoch: t.epoch,
        role: me.role.clone(),
        members: t
            .members
            .iter()
            .map(|m| {
                let r = st.recipients.get(&m.user);
                Member {
                    user_id: m.user.clone(),
                    label: m.label.clone(),
                    role: m.role.clone(),
                    status: m.status.clone(),
                    recipient: r.map(|r| r.0.clone()),
                    fingerprint: r.map(|r| r.1.clone()),
                    joined_at: T0.into(),
                    has_key: st
                        .keys
                        .get(&(team.to_owned(), m.user.clone()))
                        .is_some_and(|k| k.0 == t.epoch && t.epoch > 0),
                }
            })
            .collect(),
        invites: if me.role == "admin" {
            t.invites
                .iter()
                .map(|i| Invite {
                    invite_id: i.id.clone(),
                    email: i.email.clone(),
                    expires_at: "2026-12-10T08:00:00Z".into(),
                    max_uses: i.max,
                    uses: i.uses,
                })
                .collect()
        } else {
            Vec::new()
        },
    })
}

impl TeamServer for FakeClient {
    fn put_recipient(&self, recipient: &str, fingerprint: &str) -> TeamResult<()> {
        self.with("PUT /me/recipient", |st, me| {
            let new = (recipient.to_owned(), fingerprint.to_owned());
            if st.recipients.get(me).is_some_and(|old| *old != new) {
                st.shares.retain(|s| s.member != me);
                st.keys.retain(|(_, u), _| u != me);
            }
            st.recipients.insert(me.to_owned(), new);
            Ok(())
        })
    }

    fn list(&self) -> TeamResult<TeamList> {
        self.with("GET /teams", |st, me| {
            let teams = st
                .teams
                .iter()
                .filter_map(|(id, t)| {
                    let m = t.members.iter().find(|m| m.user == me)?;
                    Some(TeamSummary {
                        team_id: id.clone(),
                        name: t.name.clone(),
                        role: m.role.clone(),
                        status: m.status.clone(),
                        epoch: t.epoch,
                        member_count: t.members.len() as i64,
                    })
                })
                .collect();
            let email = st.emails.get(me).cloned().unwrap_or_default();
            let invites = st
                .teams
                .iter()
                .flat_map(|(id, t)| {
                    t.invites
                        .iter()
                        .filter(|i| i.email.as_deref() == Some(email.as_str()))
                        .map(|i| OpenInvite {
                            invite_id: i.id.clone(),
                            team_id: id.clone(),
                            team_name: t.name.clone(),
                            invited_by: t.members[0].label.clone(),
                            expires_at: "2026-12-10T08:00:00Z".into(),
                        })
                })
                .collect();
            Ok(TeamList { teams, invites })
        })
    }

    fn create(&self, name: &str, label: &str) -> TeamResult<TeamDetail> {
        self.with("POST /teams", |st, me| {
            let id = st.id();
            st.teams.insert(
                id.clone(),
                FTeam {
                    name: name.to_owned(),
                    epoch: 0,
                    members: vec![FMember {
                        user: me.to_owned(),
                        label: label.to_owned(),
                        role: "admin".into(),
                        status: "active".into(),
                    }],
                    invites: Vec::new(),
                },
            );
            detail(st, &id, me)
        })
    }

    fn show(&self, team: &str) -> TeamResult<TeamDetail> {
        self.with("GET /teams/{team}", |st, me| detail(st, team, me))
    }

    fn rename(&self, team: &str, name: &str) -> TeamResult<()> {
        self.with("PATCH /teams/{team}", |st, me| {
            st.admin(team, me)?;
            st.teams.get_mut(team).unwrap().name = name.to_owned();
            Ok(())
        })
    }

    fn delete(&self, team: &str) -> TeamResult<()> {
        self.with("DELETE /teams/{team}", |st, me| {
            st.admin(team, me)?;
            st.teams.remove(team);
            st.shares.retain(|s| s.team != team);
            st.keys.retain(|(t, _), _| t != team);
            Ok(())
        })
    }

    fn invite(&self, team: &str, req: &InviteRequest) -> TeamResult<Value> {
        self.with("POST /teams/{team}/invites", |st, me| {
            st.admin(team, me)?;
            let id = st.id();
            let code = format!("CODE{}", st.next);
            st.teams.get_mut(team).unwrap().invites.push(FInvite {
                id: id.clone(),
                code: code.clone(),
                email: req.email.clone(),
                uses: 0,
                max: i64::from(req.uses.unwrap_or(10)),
            });
            Ok(json!({"inviteId": id, "code": code, "emailed": false,
                      "link": format!("https://haryx.wecoap.com/platform/join/{code}")}))
        })
    }

    fn revoke(&self, team: &str, invite: &str) -> TeamResult<()> {
        self.with("DELETE /teams/{team}/invites/{invite}", |st, me| {
            st.admin(team, me)?;
            st.teams
                .get_mut(team)
                .unwrap()
                .invites
                .retain(|i| i.id != invite);
            Ok(())
        })
    }

    fn join(&self, joining: &Joining, label: &str) -> TeamResult<Value> {
        self.with("POST /teams/join", |st, me| {
            if !st.recipients.contains_key(me) {
                return Err(api("no_recipient"));
            }
            let email = st.emails.get(me).cloned();
            let found = st.teams.iter().find_map(|(id, t)| {
                t.invites
                    .iter()
                    .find(|i| match joining {
                        Joining::Code(c) => i.code == *c && i.uses < i.max,
                        Joining::Invite(x) => i.id == *x && i.email == email,
                    })
                    .map(|i| (id.clone(), i.id.clone()))
            });
            let Some((team, invite)) = found else {
                return Err(api("invite_invalid"));
            };
            if st.member(&team, me).is_some() {
                return Err(api("already_member"));
            }
            let t = st.teams.get_mut(&team).unwrap();
            if let Some(i) = t.invites.iter_mut().find(|i| i.id == invite) {
                i.uses += 1;
            }
            t.members.push(FMember {
                user: me.to_owned(),
                label: label.to_owned(),
                role: "member".into(),
                status: "pending".into(),
            });
            Ok(json!({"teamId": team, "name": t.name, "status": "pending"}))
        })
    }

    fn approve(&self, team: &str, user: &str) -> TeamResult<()> {
        self.with("POST approve", |st, me| {
            st.admin(team, me)?;
            let t = st.teams.get_mut(team).unwrap();
            let m = t
                .members
                .iter_mut()
                .find(|m| m.user == user)
                .ok_or_else(|| api("not_found"))?;
            m.status = "active".into();
            Ok(())
        })
    }

    fn set_role(&self, team: &str, user: &str, role: &str) -> TeamResult<()> {
        self.with("PATCH member", |st, me| {
            st.admin(team, me)?;
            let t = st.teams.get_mut(team).unwrap();
            let admins = t.members.iter().filter(|m| m.role == "admin").count();
            let m = t
                .members
                .iter_mut()
                .find(|m| m.user == user)
                .ok_or_else(|| api("not_found"))?;
            if m.role == "admin" && role != "admin" && admins == 1 {
                return Err(api("last_admin"));
            }
            m.role = role.to_owned();
            Ok(())
        })
    }

    fn remove_member(&self, team: &str, user: &str) -> TeamResult<()> {
        self.with("DELETE member", |st, me| {
            if me != user {
                st.admin(team, me)?;
            } else {
                st.member(team, me).ok_or(TeamError::NotInTeam)?;
            }
            let t = st.teams.get_mut(team).unwrap();
            let admins = t.members.iter().filter(|m| m.role == "admin").count();
            let is_admin = t
                .members
                .iter()
                .any(|m| m.user == user && m.role == "admin");
            if is_admin && admins == 1 {
                return Err(api("last_admin"));
            }
            t.members.retain(|m| m.user != user);
            st.drop_member_data(team, user);
            Ok(())
        })
    }

    fn shares(&self, team: &str) -> TeamResult<Vec<ShareRow>> {
        self.with("GET /teams/{team}/shares", |st, me| {
            let admin = st.active(team, me)?.role == "admin";
            Ok(st
                .shares
                .iter()
                .filter(|s| s.team == team && (admin || s.member == me))
                .map(|s| ShareRow {
                    share_id: s.share.clone(),
                    member_id: s.member.clone(),
                    scope: s.scope.clone(),
                    version: s.version,
                    updated_at: T0.into(),
                    body: (s.member == me).then(|| s.body.clone()),
                })
                .collect())
        })
    }

    fn put_share(
        &self,
        team: &str,
        share: &str,
        member: &str,
        scope: &str,
        body: &str,
    ) -> TeamResult<()> {
        self.with("PUT /teams/{team}/shares/{share}/{member}", |st, me| {
            st.admin(team, me)?;
            st.active(team, member)
                .map_err(|_| api("member_not_active"))?;
            if let Some(s) = st
                .shares
                .iter_mut()
                .find(|s| s.team == team && s.share == share && s.member == member)
            {
                s.scope = scope.to_owned();
                s.body = body.to_owned();
                s.version += 1;
            } else {
                st.shares.push(FShare {
                    team: team.to_owned(),
                    share: share.to_owned(),
                    member: member.to_owned(),
                    scope: scope.to_owned(),
                    body: body.to_owned(),
                    version: 1,
                });
            }
            Ok(())
        })
    }

    fn delete_share(&self, team: &str, share: &str) -> TeamResult<()> {
        self.with("DELETE /teams/{team}/shares/{share}", |st, me| {
            st.admin(team, me)?;
            st.shares.retain(|s| !(s.team == team && s.share == share));
            Ok(())
        })
    }

    fn delete_share_row(&self, team: &str, share: &str, member: &str) -> TeamResult<()> {
        self.with("DELETE /teams/{team}/shares/{share}/{member}", |st, me| {
            st.admin(team, me)?;
            st.shares
                .retain(|s| !(s.team == team && s.share == share && s.member == member));
            Ok(())
        })
    }

    fn share_labels(&self, team: &str) -> TeamResult<Vec<LabelRow>> {
        self.with("GET /teams/{team}/share-labels", |st, me| {
            let admin = st.active(team, me)?.role == "admin";
            Ok(st
                .labels
                .iter()
                .filter(|((t, share), _)| {
                    t == team
                        && st.shares.iter().any(|s| {
                            s.team == team && s.share == *share && (admin || s.member == me)
                        })
                })
                .map(|((_, share), (epoch, label, version))| LabelRow {
                    share_id: share.clone(),
                    label: label.clone(),
                    epoch: *epoch,
                    version: *version,
                    updated_at: T0.into(),
                })
                .collect())
        })
    }

    fn put_share_label(&self, team: &str, share: &str, epoch: i64, label: &str) -> TeamResult<()> {
        self.with("PUT /teams/{team}/share-labels/{share}", |st, me| {
            st.admin(team, me)?;
            if epoch != st.team(team)?.epoch || epoch < 1 {
                return Err(api("version_mismatch"));
            }
            if !st.shares.iter().any(|s| s.team == team && s.share == share) {
                return Err(api("not_found"));
            }
            let entry = st
                .labels
                .entry((team.to_owned(), share.to_owned()))
                .or_insert((epoch, String::new(), 0));
            *entry = (epoch, label.to_owned(), entry.2 + 1);
            Ok(())
        })
    }

    fn my_key(&self, team: &str) -> TeamResult<Option<(i64, String)>> {
        self.with("GET /teams/{team}/keys/me", |st, me| {
            st.active(team, me)?;
            let epoch = st.team(team)?.epoch;
            Ok(st
                .keys
                .get(&(team.to_owned(), me.to_owned()))
                .filter(|k| k.0 == epoch)
                .cloned())
        })
    }

    fn put_keys(
        &self,
        team: &str,
        epoch: i64,
        wrapped: &BTreeMap<String, String>,
    ) -> TeamResult<()> {
        self.with("PUT /teams/{team}/keys", |st, me| {
            st.admin(team, me)?;
            let current = st.team(team)?.epoch;
            if epoch == current + 1 {
                st.keys.retain(|(t, _), _| t != team);
                st.labels.retain(|(t, _), _| t != team);
                st.rows.insert(team.to_owned(), Arc::new(Memory::default()));
                st.teams.get_mut(team).unwrap().epoch = epoch;
            } else if epoch != current || current == 0 {
                return Err(api("version_mismatch"));
            }
            for (user, body) in wrapped {
                st.active(team, user)?;
                st.keys
                    .insert((team.to_owned(), user.clone()), (epoch, body.clone()));
            }
            Ok(())
        })
    }

    fn rows(&self, team: &str) -> Box<dyn Remote + Send + Sync> {
        Box::new(FakeRows {
            server: Arc::clone(&self.server),
            user: self.user.clone(),
            team: team.to_owned(),
        })
    }
}

/// A team's rows, readable only by its active members.
pub struct FakeRows {
    server: Arc<FakeServer>,
    user: String,
    team: String,
}

impl FakeRows {
    fn rows(&self) -> Result<Arc<Memory>, SyncError> {
        let mut st = self.server.st.lock().unwrap();
        if st.active(&self.team, &self.user).is_err() {
            return Err(SyncError::Server("HTTP 404: not_member".into()));
        }
        Ok(Arc::clone(st.rows.entry(self.team.clone()).or_default()))
    }
}

impl Remote for FakeRows {
    fn list(&self) -> Result<Vec<Row>, SyncError> {
        self.rows()?.list()
    }

    fn list_kind(&self, kind: &str) -> Result<Listing, SyncError> {
        self.rows()?.list_kind(kind)
    }

    fn insert(&self, kind: &str, key: &str, body: &str) -> Result<Option<Row>, SyncError> {
        self.rows()?.insert(kind, key, body)
    }

    fn update(
        &self,
        kind: &str,
        key: &str,
        body: &str,
        version: i64,
    ) -> Result<Option<Row>, SyncError> {
        self.rows()?.update(kind, key, body, version)
    }

    fn delete(&self, kind: &str, key: &str) -> Result<(), SyncError> {
        self.rows()?.delete(kind, key)
    }

    fn delete_all(&self) -> Result<(), SyncError> {
        self.rows()?.delete_all()
    }
}
