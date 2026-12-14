//! `haryx brain auth …` and `haryx brain repos`: the GitHub sign-ins git can use, the one chosen on
//! this machine, and the private repositories it reaches (offered when setting up a new machine).

use std::io::Read;

use haryx_core::PROG;
use haryx_core::account::{self, Backend, SessionStore, browser};
use haryx_core::brain::auth::{self, Sources, Way};
use haryx_core::brain::github;
use haryx_core::printer::{accent, dimmed, yellowed};
use serde_json::{Value, json};

use super::{Ctx, Failure, LINK_TIMEOUT, fail, ok_json, token_store};
use crate::cli::AuthChoice;

pub(super) fn sources(ctx: &Ctx) -> Sources<'_> {
    Sources {
        wecoap: Box::new(|| wecoap_token(ctx).ok()),
        gh: Box::new(auth::gh_token),
        token: Box::new(|| token_store(ctx).get()),
    }
}

fn wecoap_token(ctx: &Ctx) -> Result<String, String> {
    let backend = Backend::from_env();
    let session = SessionStore::for_store(&ctx.root)
        .current(&backend, jiff::Timestamp::now().as_second())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "this machine is not signed in to HaryX".to_owned())?;
    auth::broker_token(backend.issuer(), &session.access_token).map_err(|e| e.to_string())
}

pub(super) fn auth_verb(
    ctx: &Ctx,
    token_stdin: bool,
    wecoap: bool,
    clear: bool,
) -> Result<(), Failure> {
    if clear {
        token_store(ctx).clear();
        if ctx.store.config().chosen_way() == Some(Way::Token) {
            set_chosen(ctx, None)?;
        }
        if ctx.json {
            ok_json(json!({}));
        } else {
            println!(
                "Forgot the token on this machine. Revoke it on GitHub if it should stop working everywhere:\n  https://github.com/settings/personal-access-tokens"
            );
        }
        return Ok(());
    }
    if token_stdin {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| fail("io", e.to_string()))?;
        let token = auth::validate_token(&text).map_err(|m| fail("refused", m))?;
        token_store(ctx).set(&token)?;
        set_chosen(ctx, Some(Way::Token))?;
        if ctx.json {
            ok_json(json!({"auth": "token"}));
        } else {
            println!(
                "Token kept. It reaches your other machines with '{PROG} sync', end-to-end encrypted."
            );
            println!(
                "{}",
                dimmed(
                    "Use a fine-grained token with Contents read/write on the vault repository only. A lost machine means revoking it on GitHub."
                )
            );
        }
        return Ok(());
    }
    if wecoap {
        return link_wecoap(ctx);
    }
    let found = sources(ctx).pick(ctx.store.config().chosen_way());
    let way = found.as_ref().map_or("none", |(w, _)| w.as_str());
    if ctx.json {
        ok_json(json!({"auth": way}));
        return Ok(());
    }
    match way {
        "wecoap" => println!("git signs in with the GitHub account linked to your WeCoAp sign-in."),
        "gh" => println!("git signs in with the gh CLI's GitHub login."),
        "token" => println!("git signs in with the token kept by HaryX."),
        _ => println!(
            "No way in to GitHub yet. Any one of:\n  gh auth login\n  echo \"$TOKEN\" | {PROG} brain auth --token -\n  {PROG} brain auth --wecoap"
        ),
    }
    Ok(())
}

fn set_chosen(ctx: &Ctx, way: Option<Way>) -> Result<(), Failure> {
    let mut config = ctx.store.config();
    config.auth = way.map(|w| w.as_str().to_owned());
    ctx.store.save_config(&config)?;
    Ok(())
}

/// `haryx brain auth --use WAY`: git uses only this sign-in here. A way that gives no token yet is
/// refused, so the choice never leaves git with nothing.
pub(super) fn choose_way(ctx: &Ctx, choice: AuthChoice) -> Result<(), Failure> {
    let way = match choice {
        AuthChoice::Auto => None,
        AuthChoice::Wecoap => Some(Way::Wecoap),
        AuthChoice::Gh => Some(Way::Gh),
        AuthChoice::Token => Some(Way::Token),
    };
    if let Some(way) = way
        && sources(ctx).token(way).is_none()
    {
        return Err(fail(
            "auth",
            format!("{} has no GitHub sign-in on this machine", way_name(way)),
        ));
    }
    set_chosen(ctx, way)?;
    ctx.store.update_state(|s| s.auth = None)?;
    let word = way.map_or("auto", Way::as_str);
    if ctx.json {
        ok_json(json!({"auth": word}));
    } else if let Some(way) = way {
        println!("git now signs in with {} only.", way_name(way));
    } else {
        println!("git now signs in with the first way that works.");
    }
    Ok(())
}

fn way_name(way: Way) -> &'static str {
    match way {
        Way::Wecoap => "the WeCoAp GitHub link",
        Way::Gh => "the gh CLI's GitHub login",
        Way::Token => "the token kept by HaryX",
    }
}

/// `haryx brain auth --list`: each way in, whether it gives a token here, and the GitHub account
/// it signs in as, so the user can pick one.
pub(super) fn list_ways(ctx: &Ctx) -> Result<(), Failure> {
    let all = sources(ctx);
    let chosen = ctx.store.config().chosen_way();
    let ways: Vec<Value> = Way::ALL
        .into_iter()
        .map(|way| way_row(way, all.token(way).as_deref(), github::login))
        .collect();
    if ctx.json {
        ok_json(json!({"chosen": chosen.map_or("auto", Way::as_str), "ways": ways}));
        return Ok(());
    }
    for (way, row) in Way::ALL.into_iter().zip(&ways) {
        let mark = if chosen == Some(way) { "*" } else { " " };
        let detail = match (row["login"].as_str(), row["error"].as_str()) {
            (Some(login), _) => accent(login),
            (None, Some(e)) => yellowed(e),
            _ => dimmed("not signed in"),
        };
        println!("{mark} {:<7} {detail}", way.as_str());
    }
    if chosen.is_none() {
        println!(
            "{}",
            dimmed("No choice here: git uses the first that works.")
        );
    }
    println!(
        "{}",
        dimmed(&format!(
            "Choose one with '{PROG} brain auth --use <wecoap|gh|token|auto>'."
        ))
    );
    Ok(())
}

/// One `ways` entry of `brain-auth-list.json`; `login` asks GitHub only for a way that has a token.
fn way_row(
    way: Way,
    token: Option<&str>,
    login: impl Fn(&str) -> Result<String, github::GithubError>,
) -> Value {
    let (available, login, error) = match token {
        None => (false, None, None),
        Some(token) => match login(token) {
            Ok(login) => (true, Some(login), None),
            Err(e) => (true, None, Some(e.to_string())),
        },
    };
    json!({"way": way.as_str(), "available": available, "login": login, "error": error})
}

/// `haryx brain repos`: the private repositories the sign-in git uses can reach.
pub(super) fn list_repos(ctx: &Ctx) -> Result<(), Failure> {
    let (way, token) = sources(ctx)
        .pick(ctx.store.config().chosen_way())
        .ok_or_else(|| fail("auth", "Sign in to GitHub first."))?;
    let repos = github::private_repos(&token).map_err(|e| fail("auth", e.to_string()))?;
    if ctx.json {
        ok_json(json!({"auth": way.as_str(), "repos": repos}));
        return Ok(());
    }
    if repos.is_empty() {
        println!("{} reaches no private repositories.", way_name(way));
    }
    for repo in &repos {
        println!("{}", repo.name);
    }
    Ok(())
}

fn link_wecoap(ctx: &Ctx) -> Result<(), Failure> {
    let backend = Backend::from_env();
    let store = SessionStore::for_store(&ctx.root);
    let json = ctx.json;
    let show = |url: &str| {
        let opened = browser::open(url);
        if json {
            println!(
                "{}",
                json!({"event": "browser", "url": url, "opened": opened})
            );
        } else {
            println!("Opening your browser to link GitHub to your WeCoAp sign-in…");
            println!(
                "{}",
                dimmed(&format!("If it did not open, visit:\n  {url}"))
            );
        }
    };
    account::link_identity(&backend, &store, auth::IDP_ALIAS, LINK_TIMEOUT, show)
        .map_err(|e| fail("auth", e.to_string()))?;
    // Keycloak signs in even when it skipped the link: check that it is there.
    wecoap_token(ctx).map_err(|e| fail("auth", e))?;
    set_chosen(ctx, Some(Way::Wecoap))?;
    if json {
        ok_json(json!({"auth": "wecoap"}));
    } else {
        println!("GitHub linked. git now signs in through your WeCoAp account on every machine.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../packages/contracts/haryx")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn way_rows_match_the_contract() {
        let rows = vec![
            way_row(Way::Wecoap, None, |_| panic!("no token, no request")),
            way_row(Way::Gh, Some("gho_1"), |_| Ok("octocat".into())),
            way_row(Way::Token, Some("pat"), |_| {
                Err(github::GithubError::Refused)
            }),
        ];
        let doc = json!({"ok": true, "chosen": "auto", "ways": rows});
        assert_eq!(doc, fixture("brain-auth-list.json"));
    }

    #[test]
    fn the_repos_fixture_has_the_listed_shape() {
        let doc = fixture("brain-repos.json");
        let repos = vec![
            github::Repo {
                name: "octocat/second-brain".into(),
                url: "https://github.com/octocat/second-brain.git".into(),
            },
            github::Repo {
                name: "octo-org/team-notes".into(),
                url: "https://github.com/octo-org/team-notes.git".into(),
            },
        ];
        assert_eq!(doc, json!({"ok": true, "auth": "gh", "repos": repos}));
    }
}
