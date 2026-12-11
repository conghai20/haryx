//! [`TeamServer`] over the HaryX API (`server/api/internal/teams`), through [`Api`] so a refused
//! token is renewed once, as for every other API call.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{
    InviteRequest, Joining, LabelRow, ShareRow, TeamDetail, TeamError, TeamList, TeamResult,
    TeamServer,
};
use crate::account::AccountError;
use crate::oauth::http::{FetchError, HttpResponse};
use crate::sync::SyncError;
use crate::sync::remote::{Api, Listing, Method, Remote, Row, Rows, TIMEOUT, encode};

/// The team endpoints as the signed-in user.
pub struct HttpTeams {
    api: Api,
}

impl HttpTeams {
    pub fn new(api: Api) -> Self {
        HttpTeams { api }
    }

    /// `method path` with a JSON `payload`; the answer when it is a success, `Ok(None)` for a
    /// status in `none`, else the API's error code as a [`TeamError`].
    fn send(
        &self,
        method: Method,
        path: &str,
        payload: Option<&Value>,
        none: &[u16],
    ) -> TeamResult<Option<HttpResponse>> {
        let body = payload.map(Value::to_string).unwrap_or_default();
        let headers: &[(&str, &str)] = if payload.is_some() {
            &[("content-type", "application/json")]
        } else {
            &[]
        };
        match self
            .api
            .call_raw(method, path, headers, body.as_bytes(), TIMEOUT)?
        {
            Ok(resp) => Ok(Some(resp)),
            Err(FetchError::Http { status, .. }) if none.contains(&status) => Ok(None),
            Err(FetchError::Http { status, body, .. }) => {
                let code = serde_json::from_slice::<Value>(&body)
                    .ok()
                    .and_then(|v| v.get("error")?.as_str().map(str::to_owned))
                    .unwrap_or_else(|| format!("http_{status}"));
                Err(TeamError::from_api(status, &code))
            }
            Err(err) => Err(TeamError::Sync(SyncError::Account(AccountError::Network(
                err.to_string(),
            )))),
        }
    }

    fn done(&self, method: Method, path: &str, payload: Option<&Value>) -> TeamResult<()> {
        self.send(method, path, payload, &[]).map(drop)
    }

    fn read<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        payload: Option<&Value>,
    ) -> TeamResult<T> {
        let resp = self
            .send(method, path, payload, &[])?
            .ok_or_else(|| TeamError::Invalid("no answer".into()))?;
        decode(&resp)
    }
}

fn decode<T: DeserializeOwned>(resp: &HttpResponse) -> TeamResult<T> {
    serde_json::from_slice(&resp.body)
        .map_err(|e| TeamError::Sync(SyncError::Server(format!("unexpected team response: {e}"))))
}

fn team_path(team: &str) -> String {
    format!("/teams/{}", encode(team))
}

fn member_path(team: &str, user: &str) -> String {
    format!("{}/members/{}", team_path(team), encode(user))
}

fn share_path(team: &str, share: &str) -> String {
    format!("{}/shares/{}", team_path(team), encode(share))
}

impl TeamServer for HttpTeams {
    fn put_recipient(&self, recipient: &str, fingerprint: &str) -> TeamResult<()> {
        let payload = json!({"recipient": recipient, "fingerprint": fingerprint});
        self.done(Method::Put, "/me/recipient", Some(&payload))
    }

    fn list(&self) -> TeamResult<TeamList> {
        self.read(Method::Get, "/teams", None)
    }

    fn create(&self, name: &str, label: &str) -> TeamResult<TeamDetail> {
        let payload = json!({"name": name, "label": label});
        self.read(Method::Post, "/teams", Some(&payload))
    }

    fn show(&self, team: &str) -> TeamResult<TeamDetail> {
        self.read(Method::Get, &team_path(team), None)
    }

    fn rename(&self, team: &str, name: &str) -> TeamResult<()> {
        self.done(
            Method::Patch,
            &team_path(team),
            Some(&json!({"name": name})),
        )
    }

    fn delete(&self, team: &str) -> TeamResult<()> {
        self.done(Method::Delete, &team_path(team), None)
    }

    fn invite(&self, team: &str, req: &InviteRequest) -> TeamResult<Value> {
        let mut payload = serde_json::Map::new();
        if let Some(email) = &req.email {
            payload.insert("email".into(), json!(email));
        }
        if let Some(days) = req.days {
            payload.insert("days".into(), json!(days));
        }
        if let Some(uses) = req.uses {
            payload.insert("uses".into(), json!(uses));
        }
        let path = format!("{}/invites", team_path(team));
        self.read(Method::Post, &path, Some(&Value::Object(payload)))
    }

    fn revoke(&self, team: &str, invite: &str) -> TeamResult<()> {
        let path = format!("{}/invites/{}", team_path(team), encode(invite));
        self.done(Method::Delete, &path, None)
    }

    fn join(&self, joining: &Joining, label: &str) -> TeamResult<Value> {
        let payload = match joining {
            Joining::Code(code) => json!({"code": code, "label": label}),
            Joining::Invite(id) => json!({"inviteId": id, "label": label}),
        };
        self.read(Method::Post, "/teams/join", Some(&payload))
    }

    fn approve(&self, team: &str, user: &str) -> TeamResult<()> {
        let path = format!("{}/approve", member_path(team, user));
        self.done(Method::Post, &path, None)
    }

    fn set_role(&self, team: &str, user: &str, role: &str) -> TeamResult<()> {
        let payload = json!({"role": role});
        self.done(Method::Patch, &member_path(team, user), Some(&payload))
    }

    fn remove_member(&self, team: &str, user: &str) -> TeamResult<()> {
        self.done(Method::Delete, &member_path(team, user), None)
    }

    fn shares(&self, team: &str) -> TeamResult<Vec<ShareRow>> {
        self.read(Method::Get, &format!("{}/shares", team_path(team)), None)
    }

    fn put_share(
        &self,
        team: &str,
        share: &str,
        member: &str,
        scope: &str,
        body: &str,
    ) -> TeamResult<()> {
        let path = format!("{}/{}", share_path(team, share), encode(member));
        let payload = json!({"scope": scope, "body": body});
        self.done(Method::Put, &path, Some(&payload))
    }

    fn delete_share(&self, team: &str, share: &str) -> TeamResult<()> {
        self.done(Method::Delete, &share_path(team, share), None)
    }

    fn delete_share_row(&self, team: &str, share: &str, member: &str) -> TeamResult<()> {
        let path = format!("{}/{}", share_path(team, share), encode(member));
        self.done(Method::Delete, &path, None)
    }

    fn share_labels(&self, team: &str) -> TeamResult<Vec<LabelRow>> {
        self.read(
            Method::Get,
            &format!("{}/share-labels", team_path(team)),
            None,
        )
    }

    fn put_share_label(&self, team: &str, share: &str, epoch: i64, label: &str) -> TeamResult<()> {
        let path = format!("{}/share-labels/{}", team_path(team), encode(share));
        let payload = json!({"label": label, "epoch": epoch});
        self.done(Method::Put, &path, Some(&payload))
    }

    fn my_key(&self, team: &str) -> TeamResult<Option<(i64, String)>> {
        let path = format!("{}/keys/me", team_path(team));
        let Some(resp) = self.send(Method::Get, &path, None, &[404])? else {
            return Ok(None);
        };
        let value: Value = decode(&resp)?;
        let epoch = value.get("epoch").and_then(Value::as_i64);
        let wrapped = value.get("wrapped").and_then(Value::as_str);
        match (epoch, wrapped) {
            (Some(epoch), Some(wrapped)) => Ok(Some((epoch, wrapped.to_owned()))),
            _ => Err(TeamError::Sync(SyncError::Server(
                "unexpected team key response".into(),
            ))),
        }
    }

    fn put_keys(
        &self,
        team: &str,
        epoch: i64,
        wrapped: &BTreeMap<String, String>,
    ) -> TeamResult<()> {
        let payload = json!({"epoch": epoch, "wrapped": wrapped});
        self.done(
            Method::Put,
            &format!("{}/keys", team_path(team)),
            Some(&payload),
        )
    }

    fn rows(&self, team: &str) -> Box<dyn Remote + Send + Sync> {
        Box::new(TeamRows::new(self.api.clone(), team))
    }
}

/// A team's usage rows (`/teams/{team}/rows`), with the `/sync/rows` semantics.
pub struct TeamRows {
    api: Api,
    base: String,
}

impl TeamRows {
    pub fn new(api: Api, team: &str) -> Self {
        TeamRows {
            api,
            base: format!("{}/rows", team_path(team)),
        }
    }

    fn rows(&self) -> Rows<'_> {
        Rows::new(&self.api, &self.base)
    }
}

impl Remote for TeamRows {
    fn list(&self) -> Result<Vec<Row>, SyncError> {
        self.rows().list()
    }

    fn list_kind(&self, kind: &str) -> Result<Listing, SyncError> {
        self.rows().list_kind(kind)
    }

    fn insert(&self, kind: &str, key: &str, body: &str) -> Result<Option<Row>, SyncError> {
        self.rows().insert(kind, key, body)
    }

    fn update(
        &self,
        kind: &str,
        key: &str,
        body: &str,
        version: i64,
    ) -> Result<Option<Row>, SyncError> {
        self.rows().update(kind, key, body, version)
    }

    fn delete(&self, kind: &str, key: &str) -> Result<(), SyncError> {
        self.rows().delete(kind, key)
    }

    /// A team's rows are never wiped from a client; the server drops them on a new epoch.
    fn delete_all(&self) -> Result<(), SyncError> {
        Err(SyncError::Invalid(
            "a team's rows are not deleted from a client".into(),
        ))
    }
}
