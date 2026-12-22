//! `haryx ai ci`: the command side of [`haryx_core::ci`].

use haryx_core::Error;
use haryx_core::ci::{self, CiStore, Forge, Outcome, Target, TokenAccount, default_secret_for};
use haryx_core::models::get_timestamp;
use haryx_core::printer::dimmed;
use haryx_core::switcher::Switcher;
use serde_json::{Value, json};

use super::accounts::fail;
use super::profile_view::print_json;
use super::{CommandError, guard};
use crate::cli::CiAction;

pub fn run(action: &CiAction, debug: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    let switcher = Switcher::from_process(debug).map_err(fail)?;
    let store = CiStore::new(switcher.backup_dir());
    match action {
        CiAction::Status { json } => status(&switcher, &store, *json),
        CiAction::Add {
            repo,
            gitlab,
            environment,
            secret,
            account,
            group,
            no_push,
            json,
        } => {
            let request = AddRequest {
                repo,
                forge: Forge::from_input(
                    repo,
                    if *gitlab {
                        Forge::Gitlab
                    } else {
                        Forge::Github
                    },
                ),
                environment: environment.as_deref(),
                secret: secret.as_deref(),
                account: account.as_deref(),
                group: group.as_deref(),
            };
            add(&switcher, &store, &request, *no_push, *json)
        }
        CiAction::Remove {
            target,
            delete_secret,
            json,
        } => remove(&store, target, *delete_secret, *json),
        CiAction::Sync {
            target,
            force,
            dry_run,
            json,
        } => sync(
            &switcher,
            &store,
            target.as_deref(),
            *force,
            *dry_run,
            *json,
        ),
    }
}

fn target_json(target: &Target) -> Value {
    json!({
        "id": target.id(),
        "forge": target.forge,
        "repo": target.repo,
        "environment": target.environment,
        "secret": target.secret,
        "account": target.account,
        "group": target.group,
        "added": target.added,
        "pushedAccount": target.pushed.as_ref().map(|p| &p.email),
        "pushedAt": target.pushed.as_ref().map(|p| &p.at),
        "lastError": target.last_error,
    })
}

fn account_json(account: &TokenAccount) -> Value {
    json!({
        "number": account.num,
        "email": account.email,
        "credential": if account.is_api_key { "api_key" } else { "setup_token" },
        "disabled": account.disabled,
        "groups": account.groups,
        "headroom": account.headroom,
    })
}

fn status(switcher: &Switcher, store: &CiStore, json: bool) -> Result<(), CommandError> {
    let targets = store.load().map_err(fail)?;
    if json {
        let accounts = ci::token_accounts(switcher).map_err(fail)?;
        print_json(&json!({
            "targets": targets.iter().map(target_json).collect::<Vec<_>>(),
            "accounts": accounts.iter().map(account_json).collect::<Vec<_>>(),
        }));
        return Ok(());
    }
    if targets.is_empty() {
        println!("No CI secrets yet. Add one with: haryx ai ci add OWNER/REPO");
        return Ok(());
    }
    for target in &targets {
        let follows = match (&target.account, &target.group) {
            (Some(email), _) => format!("pinned to {email}"),
            (None, Some(group)) => format!("most quota left in group '{group}'"),
            (None, None) => "most quota left".into(),
        };
        println!("{}  {}", target.id(), dimmed(&follows));
        let holds = match &target.pushed {
            Some(p) => format!("holds {} since {}", p.email, p.at),
            None => "never pushed".into(),
        };
        println!("  {holds}");
        if let Some(err) = &target.last_error {
            println!("  last push failed: {err}");
        }
    }
    Ok(())
}

struct AddRequest<'a> {
    repo: &'a str,
    forge: Forge,
    environment: Option<&'a str>,
    secret: Option<&'a str>,
    account: Option<&'a str>,
    group: Option<&'a str>,
}

/// The target `request` describes, checked against the token accounts on this machine.
fn new_target(
    switcher: &Switcher,
    accounts: &[TokenAccount],
    request: &AddRequest<'_>,
) -> Result<Target, Error> {
    let forge = request.forge;
    let repo = forge.normalize_repo(request.repo)?;
    let environment = request
        .environment
        .map(|e| forge.normalize_environment(e))
        .transpose()?;
    let pinned = match request.account {
        Some(name) => {
            let (_, email, _) = switcher.resolve_account(name)?;
            let account = accounts
                .iter()
                .find(|a| a.email.eq_ignore_ascii_case(&email))
                .ok_or_else(|| {
                    Error::Validation(format!(
                        "{email} signed in through the browser: only a setup-token or API-key \
                         account can go into CI (add one with 'haryx ai add-token')"
                    ))
                })?;
            Some(account)
        }
        None => None,
    };
    let group = request.group.map(|g| g.trim().to_owned());
    if pinned.is_none() {
        let any = accounts.iter().any(|a| {
            !a.is_api_key
                && group
                    .as_deref()
                    .is_none_or(|g| a.groups.iter().any(|x| x.eq_ignore_ascii_case(g)))
        });
        if !any {
            return Err(Error::Validation(match &group {
                Some(g) => format!("group '{g}' has no setup-token account"),
                None => "there is no setup-token account yet: add one with \
                         'claude setup-token' and 'haryx ai add-token'"
                    .into(),
            }));
        }
    }
    let secret = match request.secret {
        Some(name) => forge.normalize_secret_name(name)?,
        None => default_secret_for(pinned.is_some_and(|a| a.is_api_key)).to_owned(),
    };
    Ok(Target {
        forge,
        repo,
        environment,
        secret,
        account: pinned.map(|a| a.email.clone()),
        group,
        added: get_timestamp(),
        pushed: None,
        last_error: None,
    })
}

fn add(
    switcher: &Switcher,
    store: &CiStore,
    request: &AddRequest<'_>,
    no_push: bool,
    json: bool,
) -> Result<(), CommandError> {
    let accounts = ci::token_accounts(switcher).map_err(fail)?;
    let target = new_target(switcher, &accounts, request).map_err(fail)?;
    let id = target.id();
    store
        .update(|targets| {
            if targets.iter().any(|t| t.matches(&id)) {
                return Err(Error::Validation(format!(
                    "{id} is already kept; remove it first to change it"
                )));
            }
            Ok(([targets, vec![target]].concat(), ()))
        })
        .map_err(fail)?;
    if no_push {
        if json {
            print_json(&json!({"added": id, "results": []}));
        } else {
            println!("Added {id}. The next 'haryx ai ci sync' pushes it.");
        }
        return Ok(());
    }
    let outcomes = ci::sync(
        store,
        &|| ci::token_accounts(switcher),
        &ci::push,
        Some(&id),
        false,
        false,
    )
    .map_err(fail)?;
    if json {
        print_json(&json!({"added": id, "results": outcomes}));
    } else {
        println!("Added {id}.");
        print_outcomes(&outcomes);
    }
    finish(&outcomes, json)
}

fn remove(store: &CiStore, id: &str, delete_secret: bool, json: bool) -> Result<(), CommandError> {
    let removed = store
        .update(|targets| {
            let (gone, kept): (Vec<Target>, Vec<Target>) =
                targets.into_iter().partition(|t| t.matches(id));
            let Some(target) = gone.into_iter().next() else {
                return Err(Error::AccountNotFound(format!(
                    "no CI secret '{id}': 'haryx ai ci status' lists them"
                )));
            };
            // Already gone on the forge counts as deleted, so the removal goes ahead.
            if delete_secret && let Err(why) = ci::delete(&target) {
                return Err(Error::General(format!(
                    "could not delete the secret on {}: {why}",
                    target.forge.label()
                )));
            }
            Ok((kept, target))
        })
        .map_err(fail)?;
    if json {
        print_json(&json!({"removed": removed.id(), "secretDeleted": delete_secret}));
    } else if delete_secret {
        println!(
            "Removed {} and deleted the secret on {}.",
            removed.id(),
            removed.forge.label()
        );
    } else {
        println!(
            "Removed {}. The secret stays on {} until you delete it there.",
            removed.id(),
            removed.forge.label()
        );
    }
    Ok(())
}

fn sync(
    switcher: &Switcher,
    store: &CiStore,
    only: Option<&str>,
    force: bool,
    dry_run: bool,
    json: bool,
) -> Result<(), CommandError> {
    let targets = store.load().map_err(fail)?;
    if let Some(id) = only
        && !targets.iter().any(|t| t.matches(id))
    {
        return Err(fail(Error::AccountNotFound(format!(
            "no CI secret '{id}': 'haryx ai ci status' lists them"
        ))));
    }
    // Nothing to keep: skip reading every account's credentials.
    if targets.is_empty() {
        if json {
            print_json(&json!({"results": []}));
        }
        return Ok(());
    }
    let load = || ci::token_accounts(switcher);
    let outcomes = ci::sync(store, &load, &ci::push, only, force, dry_run).map_err(fail)?;
    if json {
        print_json(&json!({"results": outcomes}));
    } else {
        print_outcomes(&outcomes);
    }
    finish(&outcomes, json)
}

fn print_outcomes(outcomes: &[Outcome]) {
    for o in outcomes {
        let account = o.account.as_deref().unwrap_or("—");
        match o.result {
            "pushed" => match &o.previous {
                Some(prev) => println!("{}: moved from {prev} to {account}", o.target),
                None => println!("{}: pushed {account}", o.target),
            },
            "would-push" => println!("{}: would push {account}", o.target),
            "unchanged" => println!(
                "{}",
                dimmed(&format!("{}: up to date ({account})", o.target))
            ),
            _ => println!(
                "{}: failed: {}",
                o.target,
                o.error.as_deref().unwrap_or("unknown error")
            ),
        }
    }
}

/// Exit 1 when any target failed, so a cron job or CI step notices.
fn finish(outcomes: &[Outcome], json: bool) -> Result<(), CommandError> {
    let failed = outcomes.iter().filter(|o| o.result == "failed").count();
    match (failed, json) {
        (0, _) => Ok(()),
        (_, true) => Err(CommandError::silent(1)),
        (n, false) => Err(CommandError {
            message: format!("Error: {n} CI secret(s) could not be pushed"),
            exit_code: 1,
        }),
    }
}
