//! Team share end to end: an admin and members, each with their own switcher, sync key and vault,
//! against one in-memory API with the server's permission rules (`fake`).

use std::sync::Arc;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::fake::{FakeClient, FakeServer};
use super::{
    Joining, TeamContext, TeamDetail, TeamError, TeamReport, TeamResult, TeamServer, keys,
    remove_member, resolve_member, resolve_team, run, shares,
};
use crate::account::Vault;
use crate::switcher::test_support::TestSwitcher;
use crate::sync::crypto::{SyncKey, seal_to};
use crate::sync::sources;

const PROJECT: &str = "https://sso.example.test/realms/haryx";
const SETUP_TOKEN: &str = "sk-ant-oat01-team-token-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const API_KEY: &str = "sk-ant-api03-team-key-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

struct Person {
    sw: TestSwitcher,
    _vault_dir: TempDir,
    vault: Vault,
    key: SyncKey,
    client: FakeClient,
}

impl Person {
    fn new(server: &Arc<FakeServer>, user: &str, email: &str) -> Self {
        let sw = TestSwitcher::linux().with_roster(json!({
            "activeAccountNumber": null, "sequence": [], "accounts": {},
        }));
        let vault_dir = TempDir::new().unwrap();
        Person {
            sw,
            vault: Vault::file(vault_dir.path().to_path_buf()),
            _vault_dir: vault_dir,
            key: SyncKey::generate(),
            client: server.client(user, email),
        }
    }

    fn ctx(&self) -> TeamContext<'_> {
        TeamContext {
            root: self.sw.backup_dir(),
            switcher: &self.sw,
            vault: &self.vault,
            server: &self.client,
            key: &self.key,
            user: &self.client.user,
            project: PROJECT,
        }
    }

    fn sync(&self) -> TeamReport {
        run(&self.ctx()).unwrap()
    }

    fn detail(&self, team: &str) -> TeamDetail {
        self.client.show(team).unwrap()
    }

    /// The slots that came from a team share: (num, email).
    fn shared(&self) -> Vec<(String, String)> {
        self.sw
            .shared_slots()
            .unwrap()
            .into_iter()
            .map(|(num, _)| {
                let email = self.sw.account_email(&num).unwrap();
                (num, email)
            })
            .collect()
    }

    fn record(&self, num: &str) -> Value {
        Value::Object(self.sw.roster())["accounts"][num].clone()
    }

    fn add_token(&self, token: &str, email: &str) -> String {
        self.sw
            .store_token_account(token, Some(email), None, true)
            .unwrap()
            .unwrap()
            .num
    }
}

/// An admin with a team, and two approved members.
struct World {
    server: Arc<FakeServer>,
    admin: Person,
    b: Person,
    c: Person,
    team: String,
}

impl World {
    fn new() -> Self {
        let server = FakeServer::new();
        let admin = Person::new(
            &server,
            "aaaaaaaa-0000-4000-8000-000000000001",
            "hai@example.com",
        );
        let b = Person::new(
            &server,
            "bbbbbbbb-0000-4000-8000-000000000002",
            "minh@example.com",
        );
        let c = Person::new(
            &server,
            "cccccccc-0000-4000-8000-000000000003",
            "an@example.com",
        );
        let team = admin.client.create("Studio", "Hai").unwrap().team_id;
        let world = World {
            server,
            admin,
            b,
            c,
            team,
        };
        world.admin.sync();
        world.join(&world.b, "Minh");
        world.join(&world.c, "An");
        world.admin.sync();
        world
    }

    /// `who` publishes a recipient, joins by code, and the admin approves.
    fn join(&self, who: &Person, label: &str) {
        who.sync();
        let invite = self
            .admin
            .client
            .invite(&self.team, &Default::default())
            .unwrap();
        let code = invite["code"].as_str().unwrap().to_owned();
        who.client.join(&Joining::Code(code), label).unwrap();
        self.admin
            .client
            .approve(&self.team, &who.client.user)
            .unwrap();
    }

    fn share(&self, account: &str, to: &[&str]) -> TeamResult<shares::Shared> {
        let to: Vec<String> = to.iter().map(|s| (*s).to_owned()).collect();
        shares::share(
            &self.admin.ctx(),
            &self.admin.detail(&self.team),
            account,
            &to,
        )
    }
}

fn set_record(p: &Person, num: &str, field: &str, value: Value) {
    let mut roster = p.sw.roster();
    roster["accounts"]
        .as_object_mut()
        .unwrap()
        .get_mut(num)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert(field.into(), value);
    p.sw.write_roster(Value::Object(roster));
}

#[test]
fn the_recipient_is_published_once_and_again_when_it_changes() {
    let server = FakeServer::new();
    let mut p = Person::new(&server, "u-1", "u@example.com");
    let count = |s: &FakeServer| {
        s.requests()
            .iter()
            .filter(|r| *r == "PUT /me/recipient")
            .count()
    };
    p.sync();
    p.sync();
    assert_eq!(count(&server), 1, "unchanged: not sent again");
    p.key = SyncKey::generate();
    p.sync();
    assert_eq!(count(&server), 2, "a new sync key is published");
}

#[test]
fn the_admin_creates_epoch_one_and_wraps_it_for_approved_members() {
    let w = World::new();
    assert_eq!(w.server.epoch(&w.team), 1);
    let detail = w.admin.detail(&w.team);
    assert!(detail.members.iter().all(|m| m.has_key), "{detail:?}");
    w.b.sync();
    let held = keys::load(&w.b.vault, &w.b.client.user, PROJECT);
    let admins = keys::load(&w.admin.vault, &w.admin.client.user, PROJECT);
    assert_eq!(
        held[&w.team].to_secret(),
        admins[&w.team].to_secret(),
        "every member holds the same team key"
    );
}

#[test]
fn a_share_to_one_member_reaches_only_them() {
    let w = World::new();
    w.admin.add_token(API_KEY, "team@example.com");
    let shared = w.share("team@example.com", &["Minh"]).unwrap();
    assert_eq!(
        shared.members.len(),
        2,
        "the member and the admin's own copy"
    );
    assert!(shared.members.contains(&w.admin.client.user));

    let report = w.b.sync();
    assert_eq!((report.shares, report.added), (1, 1), "{report:?}");
    let slots = w.b.shared();
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0].1, "team@example.com");
    let rec = w.b.record(&slots[0].0);
    assert_eq!(rec["shared"]["teamId"], w.team.as_str());
    assert_eq!(rec["shared"]["teamName"], "Studio");
    assert_eq!(rec["shared"]["sharedBy"], "Hai");
    let creds =
        w.b.sw
            .read_account_credentials(&slots[0].0, "team@example.com", false);
    assert_eq!(creds.trim(), API_KEY);

    let report = w.c.sync();
    assert_eq!(report.shares, 0);
    assert!(w.c.shared().is_empty(), "another member gets nothing");
    assert!(
        w.admin.shared().is_empty(),
        "the admin's own copy is not a second slot"
    );
}

#[test]
fn an_all_share_reaches_a_member_approved_later_after_an_admin_sync() {
    let w = World::new();
    w.admin.add_token(API_KEY, "team@example.com");
    w.share("team@example.com", &[]).unwrap();
    let late = Person::new(
        &w.server,
        "dddddddd-0000-4000-8000-000000000004",
        "d@example.com",
    );
    w.join(&late, "Dung");

    assert_eq!(late.sync().shares, 0, "no row until an admin syncs");
    w.admin.sync();
    let report = late.sync();
    assert_eq!(report.added, 1, "{report:?}");
    assert_eq!(late.shared().len(), 1);
}

#[test]
fn unshare_and_remove_drop_the_slot_and_an_active_one_is_switched_off_first() {
    let w = World::new();
    w.admin.add_token(API_KEY, "team@example.com");
    w.admin.add_token(
        "sk-ant-api03-other-key-cccccccccccccccccccccccccccccccc",
        "other@example.com",
    );
    w.share("team@example.com", &[]).unwrap();
    w.share("other@example.com", &[]).unwrap();
    let own = w.b.add_token(
        "sk-ant-api03-bs-own-key-dddddddddddddddddddddddddddddddd",
        "b-own@example.com",
    );
    w.b.sync();
    w.c.sync();
    assert_eq!(w.b.shared().len(), 2);

    // B is using the shared account when it is unshared.
    let (shared_num, _) =
        w.b.shared()
            .into_iter()
            .find(|(_, e)| e == "team@example.com")
            .unwrap();
    let mut roster = w.b.sw.roster();
    roster.insert(
        "activeAccountNumber".into(),
        json!(shared_num.parse::<i64>().unwrap()),
    );
    w.b.sw.write_roster(Value::Object(roster));

    shares::unshare(
        &w.admin.ctx(),
        &w.admin.detail(&w.team),
        "team@example.com",
        None,
    )
    .unwrap();
    let report = w.b.sync();
    assert_eq!(report.removed, 1, "{report:?}");
    let left: Vec<String> = w.b.shared().into_iter().map(|(_, e)| e).collect();
    assert_eq!(left, ["other@example.com"]);
    let active = w.b.sw.roster()["activeAccountNumber"].to_string();
    assert_ne!(active, shared_num, "switched off the removed slot");
    assert!(
        active == own || report.warnings.iter().any(|x| x.contains("was active")),
        "switched to an own account, or said why not: {report:?} active={active}"
    );

    // Removing a member drops every slot of theirs on their next sync (C has not synced since
    // the unshare, so both).
    let c_user = w.c.client.user.clone();
    remove_member(&w.admin.ctx(), &w.admin.detail(&w.team), &c_user).unwrap();
    let report = w.c.sync();
    assert_eq!(report.removed, 2, "{report:?}");
    assert!(w.c.shared().is_empty());
}

#[test]
fn rotate_replaces_the_token_in_place_keeping_local_settings() {
    let w = World::new();
    w.admin.add_token(SETUP_TOKEN, "team@example.com");
    w.share("team@example.com", &["Minh"]).unwrap();
    w.b.sync();
    let (num, _) = w.b.shared()[0].clone();
    set_record(&w.b, &num, "alias", json!("studio"));
    set_record(&w.b, &num, "priority", json!(2));

    let fresh = "sk-ant-oat01-team-token-rotated-eeeeeeeeeeeeeeeeeeeeeeeeeeee";
    w.admin.add_token(fresh, "team@example.com");
    shares::rotate(&w.admin.ctx(), &w.admin.detail(&w.team), "team@example.com").unwrap();
    let report = w.b.sync();
    assert_eq!(report.updated, 1, "{report:?}");
    assert_eq!(
        w.b.shared(),
        vec![(num.clone(), "team@example.com".to_owned())]
    );
    let creds =
        w.b.sw
            .read_account_credentials(&num, "team@example.com", false);
    assert!(creds.contains(fresh), "{creds}");
    let rec = w.b.record(&num);
    assert_eq!(rec["alias"], "studio");
    assert_eq!(rec["priority"], 2);
}

#[test]
fn a_shared_slot_is_read_only_and_never_in_the_credential_rows() {
    let w = World::new();
    w.admin.add_token(API_KEY, "team@example.com");
    w.share("team@example.com", &["Minh"]).unwrap();
    w.b.sync();
    let (num, _) = w.b.shared()[0].clone();

    let (own, _) = sources::read_accounts(&w.b.sw).unwrap();
    assert!(
        own.iter().all(|a| a.email != "team@example.com"),
        "shared slots never travel in the member's own rows"
    );
    let replacement = "sk-ant-api03-replaced-ffffffffffffffffffffffffffffffff";
    let err =
        w.b.sw
            .store_token_account(replacement, Some("team@example.com"), None, true)
            .unwrap_err();
    assert!(matches!(err, crate::Error::SharedReadOnly(_)), "{err:?}");
    let err =
        w.b.sw
            .store_token_account(
                replacement,
                Some("x@example.com"),
                Some(num.parse().unwrap()),
                true,
            )
            .unwrap_err();
    assert!(matches!(err, crate::Error::SharedReadOnly(_)), "{err:?}");
    // The member can't pass it on.
    let detail = w.b.detail(&w.team);
    let err = shares::share(&w.b.ctx(), &detail, &num, &[]).unwrap_err();
    assert!(
        matches!(err, TeamError::NotAdmin | TeamError::SharedReadOnly(_)),
        "{err:?}"
    );
}

#[test]
fn a_share_sealed_to_another_recipient_fails_closed() {
    let w = World::new();
    w.admin.add_token(API_KEY, "team@example.com");
    w.share("team@example.com", &["Minh"]).unwrap();
    let foreign = seal_to(&SyncKey::generate().recipient(), b"{\"v\":1}").unwrap();
    w.server.tamper_bodies(&w.team, &w.b.client.user, &foreign);
    let report = w.b.sync();
    assert!(w.b.shared().is_empty(), "no slot");
    assert_eq!(report.added, 0);
    assert!(
        !report.warnings.is_empty(),
        "a warning says why: {report:?}"
    );
}

#[test]
fn removing_a_member_rotates_the_team_key_away_from_them() {
    let w = World::new();
    w.b.sync();
    w.c.sync();
    let old = keys::load(&w.c.vault, &w.c.client.user, PROJECT)
        .remove(&w.team)
        .unwrap();
    let c_user = w.c.client.user.clone();
    remove_member(&w.admin.ctx(), &w.admin.detail(&w.team), &c_user).unwrap();
    assert_eq!(w.server.epoch(&w.team), 2);

    w.b.sync();
    let new = keys::load(&w.b.vault, &w.b.client.user, PROJECT)
        .remove(&w.team)
        .unwrap();
    assert_ne!(new.to_secret(), old.to_secret());
    let row = new.seal(b"usage").unwrap();
    assert!(
        old.open(&row).is_none(),
        "the removed member can't open new rows"
    );
    assert!(w.c.client.rows(&w.team).list().is_err(), "nor list them");
    w.c.sync();
    assert!(
        keys::load(&w.c.vault, &w.c.client.user, PROJECT).is_empty(),
        "and forgets the old key"
    );
}

#[test]
fn browser_logins_are_refused_and_setup_tokens_share_without_confirmation() {
    let w = World::new();
    let browser = crate::switcher::test_support::creds("browser-at", 4_102_444_800);
    w.admin.sw.write_roster(json!({
        "activeAccountNumber": 1, "sequence": [1],
        "accounts": {"1": {"email": "me@example.com", "uuid": "u-1"}},
    }));
    w.admin
        .sw
        .write_account_credentials("1", "me@example.com", &browser)
        .unwrap();
    let err = w.share("me@example.com", &[]).unwrap_err();
    assert_eq!(err.code(), "not_token_account", "{err:?}");

    w.admin.add_token(SETUP_TOKEN, "team@example.com");
    assert_eq!(w.server.share_rows(), 0);
    assert!(w.share("team@example.com", &[]).is_ok());
    assert!(w.server.share_rows() > 0, "the setup token is shared");
}

#[test]
fn teams_and_members_resolve_by_id_name_prefix_and_label() {
    let w = World::new();
    let list = w.admin.client.list().unwrap();
    assert_eq!(resolve_team(&list, None).unwrap().team_id, w.team);
    assert_eq!(resolve_team(&list, Some("Studio")).unwrap().team_id, w.team);
    assert_eq!(resolve_team(&list, Some(&w.team)).unwrap().name, "Studio");
    assert_eq!(
        resolve_team(&list, Some("Nope")).unwrap_err().code(),
        "not_in_team"
    );
    w.admin.client.create("Ops", "Hai").unwrap();
    let list = w.admin.client.list().unwrap();
    assert_eq!(
        resolve_team(&list, None).unwrap_err().code(),
        "team_ambiguous"
    );

    let members = w.admin.detail(&w.team).members;
    assert_eq!(resolve_member(&members, "minh").unwrap().label, "Minh");
    assert_eq!(resolve_member(&members, "cccc").unwrap().label, "An");
    assert_eq!(
        resolve_member(&members, &w.b.client.user).unwrap().label,
        "Minh"
    );
    assert!(resolve_member(&members, "zzz").is_err());
}

#[test]
fn a_member_who_leaves_drops_the_slots_and_the_key() {
    let w = World::new();
    w.admin.add_token(API_KEY, "team@example.com");
    w.share("team@example.com", &[]).unwrap();
    w.b.sync();
    assert_eq!(w.b.shared().len(), 1);
    let b_user = w.b.client.user.clone();
    remove_member(&w.b.ctx(), &w.b.detail(&w.team), &b_user).unwrap();
    let report = w.b.sync();
    assert_eq!(report.removed, 1, "{report:?}");
    assert!(keys::load(&w.b.vault, &w.b.client.user, PROJECT).is_empty());
}

/// The same keys, recursively, and the same JSON types where both sides have a value.
fn same_shape(actual: &Value, expected: &Value) -> bool {
    match (actual, expected) {
        (Value::Object(a), Value::Object(e)) => {
            a.len() == e.len()
                && e.iter()
                    .all(|(k, ev)| a.get(k).is_some_and(|av| same_shape(av, ev)))
        }
        (Value::Array(a), Value::Array(e)) => match (a.first(), e.first()) {
            (Some(av), Some(ev)) => same_shape(av, ev),
            _ => true,
        },
        (Value::Null, _) | (_, Value::Null) => true,
        (a, e) => std::mem::discriminant(a) == std::mem::discriminant(e),
    }
}

fn fixture(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../packages/contracts/haryx")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn team_list_and_show_json_match_the_contract_fixtures() {
    let w = World::new();
    w.admin.add_token(SETUP_TOKEN, "team@example.com");
    w.share("team@example.com", &[]).unwrap();
    // A pending member and an email invite, as in the fixture.
    let pending = Person::new(
        &w.server,
        "eeeeeeee-0000-4000-8000-000000000005",
        "e@example.com",
    );
    pending.sync();
    let code = w.admin.client.invite(&w.team, &Default::default()).unwrap()["code"]
        .as_str()
        .unwrap()
        .to_owned();
    pending.client.join(&Joining::Code(code), "Em").unwrap();
    // An open invite for the admin, from another team.
    let other = Person::new(
        &w.server,
        "ffffffff-0000-4000-8000-000000000006",
        "f@example.com",
    );
    other.sync();
    let ops = other.client.create("Ops", "Lan").unwrap().team_id;
    other
        .client
        .invite(
            &ops,
            &super::InviteRequest {
                email: Some("hai@example.com".into()),
                ..Default::default()
            },
        )
        .unwrap();

    let list = w.admin.client.list().unwrap();
    let listed = super::list_json(&list, Some(&w.admin.key.fingerprint()));
    assert!(!list.invites.is_empty());
    assert!(
        same_shape(&listed, &fixture("team-list.json")),
        "{listed:#}"
    );

    w.admin
        .client
        .invite(
            &w.team,
            &super::InviteRequest {
                email: Some("an2@example.com".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let detail = w.admin.detail(&w.team);
    let shares = shares::admin_shares(&w.admin.ctx(), &w.team).unwrap();
    let shown = super::show_json(&detail, &w.admin.client.user, &shares);
    assert!(same_shape(&shown, &fixture("team-show.json")), "{shown:#}");
    assert_eq!(shown["shares"][0]["members"].as_array().unwrap().len(), 3);
    assert_eq!(shown["myUserId"], w.admin.client.user.as_str());

    // A member sees no invites, and only the shares they hold, with themself as the member.
    let held = shares::admin_shares(&w.b.ctx(), &w.team).unwrap();
    let member = super::show_json(&w.b.detail(&w.team), &w.b.client.user, &held);
    assert_eq!(member["invites"], json!([]));
    assert_eq!(member["shares"][0]["email"], "team@example.com");
    assert_eq!(member["shares"][0]["members"], json!([w.b.client.user]));
    assert!(
        same_shape(&member, &fixture("team-show.json")),
        "{member:#}"
    );
}

/// `team`'s team key as `p` holds it after a sync.
fn team_key_of(p: &Person, team: &str) -> SyncKey {
    p.sync();
    keys::load(&p.vault, &p.client.user, PROJECT)
        .remove(team)
        .unwrap()
}

#[test]
fn every_share_is_labelled_for_the_team_key_without_its_token() {
    let w = World::new();
    w.admin.add_token(SETUP_TOKEN, "team@example.com");
    let shared = w.share("team@example.com", &["Minh"]).unwrap();

    let labels = w.server.labels(&w.team);
    let (epoch, sealed) = &labels[&shared.share_id];
    assert_eq!(*epoch, 1);
    // A member who does not hold the share still opens the label: it is sealed to the team key.
    let label = shares::ShareLabel::open(&team_key_of(&w.c, &w.team), sealed).unwrap();
    assert_eq!(label.email, "team@example.com");
    assert_eq!(label.share_id, shared.share_id);
    assert_eq!(
        (label.kind.as_str(), label.shared_by.as_str()),
        ("setup-token", "Hai")
    );
    let plain = serde_json::to_string(&label).unwrap();
    assert!(
        !plain.contains(SETUP_TOKEN) && !plain.contains("\"token\""),
        "{plain}"
    );
    assert!(w.c.key.open(sealed).is_none(), "not sealed to a sync key");

    // The server lists it to the admin and the holder, not to the member who lacks the share.
    assert_eq!(w.admin.client.share_labels(&w.team).unwrap().len(), 1);
    assert_eq!(w.b.client.share_labels(&w.team).unwrap().len(), 1);
    assert!(w.c.client.share_labels(&w.team).unwrap().is_empty());
}

#[test]
fn a_new_epoch_wipes_the_labels_and_the_admin_seals_them_again() {
    let w = World::new();
    w.admin.add_token(API_KEY, "team@example.com");
    let shared = w.share("team@example.com", &[]).unwrap();

    // A rotation on its own (as an older HaryX would leave it): no labels until the admin syncs.
    keys::rotate(&w.admin.ctx(), &w.admin.detail(&w.team)).unwrap();
    assert!(w.server.labels(&w.team).is_empty());
    let report = w.admin.sync();
    assert!(report.warnings.is_empty(), "{report:?}");
    let (epoch, sealed) = w.server.labels(&w.team)[&shared.share_id].clone();
    assert_eq!(epoch, 2);
    let label = shares::ShareLabel::open(&team_key_of(&w.b, &w.team), &sealed).unwrap();
    assert_eq!(label.kind, "api-key");

    // A labelled share is not written again on the next sync.
    let puts = |s: &FakeServer| {
        s.requests()
            .iter()
            .filter(|r| r.starts_with("PUT /teams/{team}/share-labels"))
            .count()
    };
    let before = puts(&w.server);
    w.admin.sync();
    assert_eq!(puts(&w.server), before);

    // Removing a member rotates; the admin seals the labels to the new key at once.
    let c_user = w.c.client.user.clone();
    remove_member(&w.admin.ctx(), &w.admin.detail(&w.team), &c_user).unwrap();
    let (epoch, sealed) = w.server.labels(&w.team)[&shared.share_id].clone();
    assert_eq!(epoch, 3);
    assert!(shares::ShareLabel::open(&team_key_of(&w.b, &w.team), &sealed).is_some());
}
