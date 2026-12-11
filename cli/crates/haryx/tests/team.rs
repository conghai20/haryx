//! `haryx team …` end to end: the real binary, signed in against a fake Keycloak and a fake HaryX
//! API (`common`). Sync is never unlocked here, so these are the commands that read; the share,
//! key and slot flows run against an in-memory server in `haryx-core` (`team::tests`).

// The fake `security` is a `#!/bin/sh` script.
#![cfg(unix)]

mod common;

use common::{Sandbox, contract, same_shape};
use serde_json::{Value, json};

fn json_out(out: &std::process::Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

#[test]
fn team_list_json_has_the_contract_shape() {
    let s = Sandbox::signed_in();
    let fixture = contract("team-list.json");
    s.api().set(|st| {
        st.teams = Some(json!({"teams": fixture["teams"], "invites": fixture["invites"]}));
    });
    let out = s.haryx(&["team", "list", "--json"], "");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let listed = json_out(&out);
    assert!(same_shape(&listed, &fixture), "{listed:#}");
    assert_eq!(
        listed["teams"], fixture["teams"],
        "passed through as the API has it"
    );
    assert_eq!(listed["fingerprint"], Value::Null, "sync is locked here");
}

#[test]
fn team_show_json_has_the_contract_shape() {
    let s = Sandbox::signed_in();
    let fixture = contract("team-show.json");
    let mut team = fixture.clone();
    let obj = team.as_object_mut().unwrap();
    obj.remove("shares");
    obj.remove("myUserId");
    s.api().set(|st| {
        st.teams = Some(json!({"teams": contract("team-list.json")["teams"], "invites": []}));
        st.team = Some(team);
    });
    let out = s.haryx(&["team", "show", "--json"], "");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let shown = json_out(&out);
    assert!(same_shape(&shown, &fixture), "{shown:#}");
    assert!(shown["myUserId"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(shown["members"], fixture["members"]);
}

#[test]
fn a_members_team_show_has_the_same_shape_and_no_admin_data() {
    let s = Sandbox::signed_in();
    let fixture = contract("team-show.json");
    let mut team = fixture.clone();
    let obj = team.as_object_mut().unwrap();
    obj.remove("shares");
    obj.remove("myUserId");
    obj.insert("role".into(), json!("member"));
    obj.insert("invites".into(), json!([]));
    s.api().set(|st| {
        st.teams = Some(json!({"teams": contract("team-list.json")["teams"], "invites": []}));
        st.team = Some(team);
    });
    let out = s.haryx(&["team", "show", "--json"], "");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let shown = json_out(&out);
    assert_eq!(shown["role"], "member");
    // Sync is locked here: the shares the member holds can't be opened, so none are listed.
    assert_eq!(shown["shares"], json!([]));
    assert_eq!(shown["invites"], json!([]));
}

#[test]
fn errors_use_the_json_envelope_and_the_contract_codes() {
    let s = Sandbox::signed_in();
    let out = s.haryx(&["team", "show", "--json"], "");
    assert!(!out.status.success());
    let err = json_out(&out);
    assert_eq!(err["ok"], false);
    assert_eq!(err["code"], "not_in_team");

    let out = s.haryx(&["team", "share", "a@example.com", "--json"], "");
    assert_eq!(
        json_out(&out)["code"],
        "sync_locked",
        "sharing needs the sync key"
    );

    let fixture = contract("team-list.json");
    let two = json!({"teams": [fixture["teams"][0], {
        "teamId": "0b1e2c44-9d0a-4f61-8c3e-2a5b6d7e8f91", "name": "Ops", "role": "member",
        "status": "active", "epoch": 1, "memberCount": 2}], "invites": []});
    s.api().set(|st| st.teams = Some(two));
    let out = s.haryx(&["team", "show", "--json"], "");
    assert_eq!(json_out(&out)["code"], "team_ambiguous");
}
