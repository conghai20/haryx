//! `haryx ai --provider antigravity …`: the command side of [`haryx_core::provider::antigravity`].

use haryx_core::provider::antigravity::{self, Account, AntigravityStore, agy};
use haryx_core::{AI_PROG, Error};
use serde_json::{Value, json};

use super::CommandError;
use super::accounts::fail;
use super::guard;
use super::profile_view::print_json;
use crate::cli::AntigravityAction;

/// How the commands are spelled in messages.
const CMD: &str = "haryx ai --provider antigravity";

pub fn run(action: &AntigravityAction, json: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    let store = AntigravityStore::from_process().map_err(fail)?;
    let now = jiff::Timestamp::now().as_second();
    match action {
        AntigravityAction::List => list(&store, json),
        AntigravityAction::Add { alias } => {
            let added = store.add(alias.as_deref(), now).map_err(fail)?;
            if json {
                return done(&store, true, "Added", &added);
            }
            println!(
                "Added Antigravity account {}. Sign in with Google in agy now; type /exit when \
                 you are done.",
                added.display()
            );
            agy::exec(&added, &[]).map_err(fail)
        }
        AntigravityAction::Login {
            account,
            until_signed_in,
        } => {
            let account = store.resolve(account).map_err(fail)?;
            store.mark_signed_in(account.num, now).map_err(fail)?;
            if !until_signed_in {
                return agy::exec(&account, &[]).map_err(fail);
            }
            agy::sign_in(&store, &account).map_err(fail)?;
            let who = store.email(&account).unwrap_or_else(|| "Google".into());
            println!(
                "Signed in Antigravity account {} as {who}.",
                account.display()
            );
            Ok(())
        }
        AntigravityAction::Run { account, args } => {
            let account = match account {
                Some(target) => store.resolve(target).map_err(fail)?,
                None => auto_pick(&store)?,
            };
            agy::exec(&account, args).map_err(fail)
        }
        AntigravityAction::Auto { on } => {
            if let Some(on) = on {
                store.set_auto_switch(*on).map_err(fail)?;
            }
            let on = store.auto_switch().map_err(fail)?;
            if json {
                print_json(&json!({ "provider": "antigravity", "autoSwitch": on }));
            } else if on {
                println!(
                    "Run picks most quota is on: {CMD} run, with no account, starts as the \
                     signed-in account with the most quota left."
                );
            } else {
                println!("Run picks most quota is off: {CMD} run needs an account.");
            }
            Ok(())
        }
        AntigravityAction::Alias { account, name } => {
            let renamed = store.set_alias(account, name.as_deref()).map_err(fail)?;
            done(&store, json, "Renamed", &renamed)
        }
        AntigravityAction::Remove {
            account,
            everywhere,
        } => {
            if *everywhere {
                let num = store.resolve(account).map_err(fail)?.num;
                super::sync::remove_everywhere("antigravity", &num.to_string()).map_err(fail)?;
            }
            let removed = store.remove(account).map_err(fail)?;
            done(&store, json, "Removed", &removed)?;
            super::sync::print_everywhere(*everywhere && !json);
            Ok(())
        }
        AntigravityAction::Usage { account } => usage(&store, account.as_deref(), json),
        AntigravityAction::Doctor => doctor(&store, json),
        AntigravityAction::Install => {
            agy::install().map_err(fail)?;
            doctor(&store, false)
        }
    }
}

/// One account as `list --json` shows it: the Gemini envelope, plus `signedIn` and `profile`.
fn account_json(store: &AntigravityStore, a: &Account) -> Value {
    json!({
        "num": a.num,
        "alias": a.alias,
        "provider": "antigravity",
        "credential": "google",
        "keyHint": null,
        "vertex": null,
        "active": false,
        "email": store.email(a),
        "signedIn": store.signed_in(a),
        "profile": store.profile_dir(a).display().to_string(),
        "quota": null,
    })
}

/// The accounts, each signed back in where a killed sign-in run set its sign-in aside.
fn restored(store: &AntigravityStore) -> Result<Vec<Account>, CommandError> {
    let accounts = store.list().map_err(fail)?;
    for a in &accounts {
        let _ = store.restore_sign_in(a);
    }
    Ok(accounts)
}

/// `list --json`'s payload (also a part of `haryx ai accounts`).
pub(super) fn list_payload(store: &AntigravityStore) -> Result<Value, CommandError> {
    let accounts = restored(store)?;
    Ok(json!({
        "schemaVersion": 1,
        "provider": "antigravity",
        "active": null,
        "autoSwitch": store.auto_switch().map_err(fail)?,
        "accounts": accounts.iter().map(|a| account_json(store, a)).collect::<Vec<_>>(),
    }))
}

fn list(store: &AntigravityStore, json: bool) -> Result<(), CommandError> {
    if json {
        print_json(&list_payload(store)?);
        return Ok(());
    }
    let accounts = restored(store)?;
    if accounts.is_empty() {
        println!("No Antigravity accounts yet. Add one: {CMD} add");
        return Ok(());
    }
    println!("Antigravity accounts:");
    for a in &accounts {
        let who = match (store.signed_in(a), store.email(a)) {
            (true, Some(email)) => email,
            (true, None) => "signed in".into(),
            (false, _) => format!("not signed in ({CMD} login {})", a.num),
        };
        println!(
            "  {:>2}  {:<14} {who}",
            a.num,
            a.alias.as_deref().unwrap_or("-")
        );
    }
    Ok(())
}

fn done(store: &AntigravityStore, json: bool, verb: &str, a: &Account) -> Result<(), CommandError> {
    if json {
        print_json(&json!({ "ok": true, "account": account_json(store, a), "warnings": [] }));
    } else {
        println!("{verb} Antigravity account {}", a.display());
    }
    Ok(())
}

/// The account a `run` without one starts as: with "Run picks most quota" (`auto`) on, the signed-in account with the
/// most quota left, else the first signed-in one when no quota could be read.
fn auto_pick(store: &AntigravityStore) -> Result<Account, CommandError> {
    if !store.auto_switch().map_err(fail)? {
        return Err(fail(Error::Validation(format!(
            "name an account to run, or let a run pick the most quota left: {CMD} auto on"
        ))));
    }
    let signed_in: Vec<Account> = store
        .list()
        .map_err(fail)?
        .into_iter()
        .filter(|a| store.signed_in(a))
        .collect();
    let Some(first) = signed_in.first().cloned() else {
        return Err(fail(Error::Validation(format!(
            "no Antigravity account is signed in. Add one: {CMD} add"
        ))));
    };
    let results = quotas(store, &signed_in);
    let rows = signed_in
        .iter()
        .zip(&results)
        .filter_map(|(a, r)| Some((a, r.as_deref().ok()?)));
    let picked = match antigravity::most_left(rows) {
        Some(a) => a.clone(),
        None => {
            eprintln!("Quota could not be read; starting as the first signed-in account.");
            first
        }
    };
    eprintln!(
        "Most quota left: starting Antigravity CLI as {}",
        picked.display()
    );
    Ok(picked)
}

/// Each account's quota, asked of agy in parallel (each call waits on Google's servers).
fn quotas(
    store: &AntigravityStore,
    accounts: &[Account],
) -> Vec<haryx_core::Result<Vec<agy::Quota>>> {
    std::thread::scope(|s| {
        let handles: Vec<_> = accounts
            .iter()
            .map(|a| s.spawn(move || agy::quota(store, a)))
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err(Error::General("quota check crashed".into())))
            })
            .collect()
    })
}

fn usage_json(
    accounts: &[Account],
    results: &[haryx_core::Result<Vec<agy::Quota>>],
    next: Option<i64>,
) -> Value {
    let rows: Vec<Value> = accounts
        .iter()
        .zip(results)
        .map(|(a, r)| match r {
            Ok(q) => json!({ "num": a.num, "quota": q, "error": null }),
            Err(e) => json!({ "num": a.num, "quota": null, "error": e.to_string() }),
        })
        .collect();
    json!({ "provider": "antigravity", "next": next, "accounts": rows })
}

/// `usage --json`'s rows for every account (a part of `haryx ai accounts`).
pub(super) fn usage_payload(store: &AntigravityStore) -> Result<Value, CommandError> {
    let accounts = store.list().map_err(fail)?;
    let results = quotas(store, &accounts);
    Ok(usage_json(&accounts, &results, None))
}

fn usage(store: &AntigravityStore, target: Option<&str>, json: bool) -> Result<(), CommandError> {
    let accounts = match target {
        Some(t) => vec![store.resolve(t).map_err(fail)?],
        None => store.list().map_err(fail)?,
    };
    let results = quotas(store, &accounts);
    let next = antigravity::most_left(
        accounts
            .iter()
            .zip(&results)
            .filter_map(|(a, r)| Some((a, r.as_deref().ok()?))),
    )
    .map(|a| a.num);
    if json {
        print_json(&usage_json(&accounts, &results, next));
        return Ok(());
    }
    if accounts.is_empty() {
        println!("No Antigravity accounts yet. Add one: {CMD} add");
    }
    for (a, r) in accounts.iter().zip(&results) {
        println!("{} {}", a.display(), store.email(a).unwrap_or_default());
        match r {
            Ok(q) => {
                for b in q {
                    println!(
                        "  {:<24} {:<7} {:>4.0}% left{}",
                        b.group,
                        b.window,
                        b.remaining_fraction * 100.0,
                        b.reset_time
                            .as_deref()
                            .map_or(String::new(), |t| format!(", resets {t}"))
                    );
                }
            }
            Err(e) => println!("  {e}"),
        }
    }
    Ok(())
}

fn doctor(store: &AntigravityStore, json: bool) -> Result<(), CommandError> {
    let bin = agy::bin().ok();
    let version = bin.as_deref().and_then(agy::version);
    let supported = version.as_deref().is_some_and(agy::is_supported);
    let accounts = store.list().map(|a| a.len()).unwrap_or(0);
    let install = agy::install_line(
        std::env::var_os("PATH").as_deref(),
        cfg!(target_os = "macos"),
    );
    if json {
        print_json(&json!({
            "provider": "antigravity",
            "installed": bin.is_some(),
            "path": bin.as_ref().map(|p| p.display().to_string()),
            "version": version,
            "supported": supported,
            "minVersion": antigravity::MIN_VERSION,
            "install": install,
            "accounts": accounts,
        }));
        return Ok(());
    }
    match (&bin, &version) {
        (None, _) => {
            println!("Antigravity CLI: not installed. Install it: {CMD} install ({install})")
        }
        (Some(path), None) => println!(
            "Antigravity CLI: {} (its version could not be read)",
            path.display()
        ),
        (Some(path), Some(v)) if supported => println!("Antigravity CLI {v}: {}", path.display()),
        (Some(_), Some(v)) => println!(
            "Antigravity CLI {v} is too old: {AI_PROG} --provider antigravity needs {} or newer. \
             Update it: {CMD} install",
            antigravity::MIN_VERSION
        ),
    }
    println!("Antigravity accounts: {accounts}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str =
        include_str!("../../../../../packages/contracts/haryx/antigravity-list.json");
    const USAGE: &str =
        include_str!("../../../../../packages/contracts/haryx/antigravity-usage.json");

    fn keys(v: &Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }

    #[test]
    fn list_json_matches_the_contract() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AntigravityStore::at(&tmp.path().join("store"), &tmp.path().join("home"));
        let a = store.add(Some("personal"), 0).unwrap();
        let fixture: Value = serde_json::from_str(LIST).unwrap();
        let ours = account_json(&store, &a);
        assert_eq!(keys(&ours), keys(&fixture["accounts"][0]));
        assert_eq!(ours["credential"], "google");
        assert_eq!(ours["signedIn"], false);
        assert_eq!(ours["email"], Value::Null);
    }

    #[test]
    fn usage_fixture_uses_the_quota_field_names() {
        let fixture: Value = serde_json::from_str(USAGE).unwrap();
        let ours = serde_json::to_value(agy::Quota {
            group: "Gemini Models".into(),
            window: "weekly".into(),
            remaining_fraction: 0.91,
            reset_time: Some("2026-12-08T06:15:37Z".into()),
        })
        .unwrap();
        assert_eq!(ours, fixture["accounts"][0]["quota"][0]);
    }
}
