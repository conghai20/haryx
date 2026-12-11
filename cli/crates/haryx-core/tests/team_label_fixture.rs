//! The team share label fixture the web platform's tests open
//! (`apps/platform/src/lib/fixtures/team-label-fixture.json`).
//!
//! The web unwraps the team key with the user's sync key, then opens share labels with it
//! (`docs/team-shares-web-plan.md`). This test seals both with the real Rust code, and on every run
//! checks that the committed fixture still opens here, so a Rust change that would strand the
//! browser fails in Rust.
//!
//! age encryption is randomised, so the fixture is written only when it is missing or when
//! `HARYX_WRITE_BROWSER_FIXTURE=1` is set; otherwise it is only verified.

use std::path::PathBuf;

use haryx_core::sync::crypto::{SyncKey, seal_to};
use haryx_core::team::shares::{ShareBody, ShareLabel};

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    /// The member's sync key, `AGE-SECRET-KEY-1…`, as an unlock recovers it.
    sync_secret: String,
    /// `GET /teams/{team}/keys/me`: the team key's secret sealed to the sync key's recipient.
    wrapped: String,
    team_secret: String,
    /// `GET /teams/{team}/share-labels` rows.
    labels: Vec<Label>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Label {
    share_id: String,
    label: String,
    epoch: i64,
    version: i64,
    updated_at: String,
    /// The exact plaintext the label opens to; `null` for one sealed to another team key.
    plain: Option<String>,
}

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../apps/platform/src/lib/fixtures/team-label-fixture.json")
}

fn body(share_id: &str, email: &str, alias: Option<&str>, org: Option<&str>) -> ShareBody {
    ShareBody {
        v: 1,
        team_id: "7b1e2c44-9d0a-4f61-8c3e-2a5b6d7e8f90".into(),
        share_id: share_id.into(),
        kind: "setup-token".into(),
        email: email.into(),
        org: org.map(str::to_owned),
        token: "sk-ant-oat01-fixture-not-real".into(),
        alias: alias.map(str::to_owned),
        shared_by: "Hải".into(),
        scope: "all".into(),
        rotated_at: "2026-12-11T00:00:00Z".into(),
    }
}

fn label(key: &SyncKey, share_id: &str, b: &ShareBody, opens: bool) -> Label {
    let l = ShareLabel::of(b);
    Label {
        share_id: share_id.into(),
        label: l.seal(key).unwrap(),
        epoch: 2,
        version: 1,
        updated_at: "2026-12-11T00:00:00Z".into(),
        plain: opens.then(|| serde_json::to_string(&l).unwrap()),
    }
}

fn generate() -> Fixture {
    let sync = SyncKey::generate();
    let team = SyncKey::generate();
    let wrapped = seal_to(&sync.recipient(), team.to_secret().as_bytes()).unwrap();
    let a = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";
    let b = "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e";
    let c = "3c4d5e6f-7a8b-4c9d-8e1f-2a3b4c5d6e7f";
    Fixture {
        sync_secret: sync.to_secret(),
        wrapped,
        team_secret: team.to_secret(),
        labels: vec![
            label(
                &team,
                a,
                &body(a, "team@example.com", Some("Studio"), Some("org-1111")),
                true,
            ),
            label(&team, b, &body(b, "ops@example.com", None, None), true),
            // Sealed to an older team key: the web skips it, as for a missing label.
            label(
                &SyncKey::generate(),
                c,
                &body(c, "old@example.com", None, None),
                false,
            ),
        ],
    }
}

fn verify(fx: &Fixture) {
    let sync = SyncKey::from_secret(&fx.sync_secret).unwrap();
    let secret = String::from_utf8(sync.open(&fx.wrapped).unwrap()).unwrap();
    assert_eq!(secret, fx.team_secret);
    let team = SyncKey::from_secret(&secret).unwrap();
    for l in &fx.labels {
        let opened = ShareLabel::open(&team, &l.label).map(|x| serde_json::to_string(&x).unwrap());
        assert_eq!(opened, l.plain, "{}", l.share_id);
        if let Some(plain) = &l.plain {
            assert!(!plain.contains("sk-ant"), "a label never holds a token");
        }
    }
}

#[test]
fn the_team_label_fixture_opens_in_rust() {
    let path = fixture_path();
    if !path.exists() || std::env::var_os("HARYX_WRITE_BROWSER_FIXTURE").is_some() {
        let text = serde_json::to_string_pretty(&generate()).unwrap();
        std::fs::write(&path, text + "\n").unwrap();
    }
    let fx: Fixture = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    verify(&fx);
}
