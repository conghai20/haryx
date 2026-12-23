//! `haryx ai --provider gemini …`: the command side of [`haryx_core::provider::gemini`].

use std::io::BufRead;

use haryx_core::provider::gemini::{
    self, Account, GeminiStore, NewAccount, Vertex, home, install, usage,
};
use haryx_core::switcher::prompt_secret;
use haryx_core::usage_history::{pricing, report};
use haryx_core::{AI_PROG, Error};
use serde_json::{Value, json};

use super::accounts::fail;
use super::profile_view::print_json;
use super::{CommandError, guard};
use crate::cli::GeminiAction;

/// How the commands are spelled in messages.
const CMD: &str = "haryx ai --provider gemini";

pub fn run(action: &GeminiAction, json: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    let store = GeminiStore::from_process().map_err(fail)?;
    let now = jiff::Timestamp::now().as_second();
    match action {
        GeminiAction::List => list(&store, json),
        GeminiAction::AddKey { key, alias } => {
            let key = read_key(key.as_deref(), "Gemini API key: ")?;
            let added = store
                .add(NewAccount::ApiKey { key }, alias.as_deref(), now)
                .map_err(fail)?;
            done(&store, json, "Added", &added, &[])
        }
        GeminiAction::AddVertex {
            project,
            location,
            key,
            alias,
        } => {
            let key = match key {
                Some(k) => Some(read_key(Some(k), "Express-mode key: ")?),
                None => None,
            };
            let vertex = Vertex {
                project: project.clone(),
                location: location.clone(),
            };
            let added = store
                .add(NewAccount::Vertex { vertex, key }, alias.as_deref(), now)
                .map_err(fail)?;
            done(&store, json, "Added", &added, &[])
        }
        GeminiAction::Switch { account } => {
            let switched = store.switch(account, now).map_err(fail)?;
            let warnings = [shell_overrides(), env_file_warnings(&store)].concat();
            done(
                &store,
                json,
                "Plain `gemini` now uses",
                &switched,
                &warnings,
            )
        }
        GeminiAction::Run { account, args } => run_as(&store, account.as_deref(), args),
        GeminiAction::Alias { account, name } => {
            let renamed = store.set_alias(account, name.as_deref()).map_err(fail)?;
            done(&store, json, "Renamed", &renamed, &[])
        }
        GeminiAction::Remove {
            account,
            everywhere,
        } => {
            if *everywhere {
                let num = store.resolve(account).map_err(fail)?.num;
                super::sync::remove_everywhere("gemini", &num.to_string()).map_err(fail)?;
            }
            let removed = store.remove(account).map_err(fail)?;
            done(&store, json, "Removed", &removed, &[])?;
            super::sync::print_everywhere(*everywhere && !json);
            Ok(())
        }
        GeminiAction::Usage {
            by,
            since,
            account,
            project,
        } => usage_report(
            &store,
            by,
            since,
            account.as_deref(),
            project.clone(),
            json,
            now,
        ),
        GeminiAction::Doctor => doctor(&store, json),
        GeminiAction::Install => install(),
    }
}

/// One account as `list --json` and the other commands' JSON show it.
fn account_json(a: &Account, active: Option<i64>) -> Value {
    json!({
        "num": a.num,
        "alias": a.alias,
        "provider": "gemini",
        "credential": a.credential.name(),
        "keyHint": a.key_hint,
        "vertex": a.vertex,
        "active": active == Some(a.num),
        "email": null,
        "quota": null,
    })
}

fn describe(a: &Account) -> String {
    match (&a.vertex, &a.key_hint) {
        (Some(v), hint) => format!(
            "Vertex {} ({}){}",
            v.project,
            v.location,
            hint.as_ref()
                .map_or(String::new(), |h| format!(", key …{h}"))
        ),
        (None, Some(h)) => format!("API key …{h}"),
        (None, None) => "API key".into(),
    }
}

/// `list --json`'s payload (also a part of `haryx ai accounts`).
pub(super) fn list_payload(store: &GeminiStore) -> Result<Value, CommandError> {
    let (accounts, active) = store.list().map_err(fail)?;
    Ok(json!({
        "schemaVersion": 1,
        "provider": "gemini",
        "active": active,
        "accounts": accounts.iter().map(|a| account_json(a, active)).collect::<Vec<_>>(),
    }))
}

fn list(store: &GeminiStore, json: bool) -> Result<(), CommandError> {
    if json {
        print_json(&list_payload(store)?);
        return Ok(());
    }
    let (accounts, active) = store.list().map_err(fail)?;
    if accounts.is_empty() {
        println!("No Gemini accounts yet. Add one: {CMD} add-key");
        return Ok(());
    }
    println!("Gemini accounts:");
    for a in &accounts {
        let mark = if active == Some(a.num) {
            "  (default)"
        } else {
            ""
        };
        println!(
            "  {:>2}  {:<14} {}{mark}",
            a.num,
            a.alias.as_deref().unwrap_or("-"),
            describe(a)
        );
    }
    Ok(())
}

/// Print what a change did. `account.active` is read back from the store, so it is true after a
/// switch and false for a removed account.
fn done(
    store: &GeminiStore,
    json: bool,
    verb: &str,
    a: &Account,
    warnings: &[String],
) -> Result<(), CommandError> {
    if json {
        let active = store.list().ok().and_then(|(_, active)| active);
        print_json(&json!({
            "ok": true,
            "account": account_json(a, active),
            "warnings": warnings,
        }));
    } else {
        println!("{verb} Gemini account {}: {}", a.display(), describe(a));
        for w in warnings {
            eprintln!("Note: {w}");
        }
    }
    Ok(())
}

/// Where the default `.env` a switch writes does not reach a plain `gemini` started in this
/// folder: a project's `.env`, or a folder Gemini CLI does not trust ([`gemini::reach`]).
fn env_file_warnings(store: &GeminiStore) -> Vec<String> {
    let gemini_dir = store.default_gemini_dir();
    let (Some(home), Ok(cwd)) = (gemini_dir.parent(), std::env::current_dir()) else {
        return Vec::new();
    };
    gemini::reach::warnings(home, &cwd, &format!("{CMD} run"))
}

/// Variables in this shell that a plain `gemini` started from it would use instead of the switch.
fn shell_overrides() -> Vec<String> {
    let set: Vec<&str> = home::AUTH_VARS
        .iter()
        .copied()
        .filter(|v| *v != "GEMINI_CLI_HOME")
        .filter(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
        .collect();
    if set.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "{} is set in this shell and wins over the switch; `{CMD} run` always uses the account \
         you name",
        set.join(", ")
    )]
}

/// A key from the argument, stdin (`-`), or a hidden prompt.
pub(super) fn read_key(given: Option<&str>, question: &str) -> Result<String, CommandError> {
    let key = match given {
        Some("-") => {
            let mut line = String::new();
            std::io::stdin()
                .lock()
                .read_line(&mut line)
                .map_err(|e| fail(Error::Io(e)))?;
            line.trim().to_owned()
        }
        Some(k) => k.trim().to_owned(),
        None => prompt_secret(question)
            .unwrap_or_default()
            .trim()
            .to_owned(),
    };
    if key.is_empty() {
        return Err(fail(Error::Validation("no key given".into())));
    }
    Ok(key)
}

fn run_as(store: &GeminiStore, target: Option<&str>, args: &[String]) -> Result<(), CommandError> {
    let account = match target {
        Some(t) => store.resolve(t).map_err(fail)?,
        None => {
            let (accounts, active) = store.list().map_err(fail)?;
            let default = accounts.into_iter().find(|a| Some(a.num) == active);
            default.ok_or_else(|| {
                fail(Error::AccountNotFound(format!(
                    "no default Gemini account: name one ({CMD} run NUM|ALIAS) or set one with \
                     {CMD} switch"
                )))
            })?
        }
    };
    let (home_dir, warnings) = home::prepare(store, &account).map_err(fail)?;
    for w in warnings {
        eprintln!("Note: {w}");
    }
    home::exec_gemini(store, &account, &home_dir, args).map_err(fail)
}

fn usage_report(
    store: &GeminiStore,
    by: &str,
    since: &str,
    account: Option<&str>,
    project: Option<String>,
    json: bool,
    now: i64,
) -> Result<(), CommandError> {
    let since = report::parse_since(since, now).ok_or_else(|| CommandError {
        message: format!(
            "Error: --since takes 24h, 7d, 30d, all or a date (YYYY-MM-DD), not {since:?}"
        ),
        exit_code: 2,
    })?;
    let by = report::By::parse(by).ok_or_else(|| CommandError {
        message: "Error: --by takes account, project, session, model or day".into(),
        exit_code: 2,
    })?;
    let account = account
        .map(|a| store.resolve(a).map(|a| a.num))
        .transpose()
        .map_err(fail)?;
    let q = report::Query {
        since,
        by,
        account,
        project,
    };
    let mut payload = report::report(&usage::rows(store, since), &q);
    if let Value::Object(map) = &mut payload {
        map.insert("pricesAsOf".into(), json!(pricing::gemini_as_of()));
        map.insert("provider".into(), json!("gemini"));
    }
    if json {
        print_json(&payload);
    } else {
        super::usage::print_report(&payload);
    }
    Ok(())
}

fn doctor(store: &GeminiStore, json: bool) -> Result<(), CommandError> {
    let bin = home::gemini_bin().ok();
    let version = bin.as_deref().and_then(home::gemini_version);
    let supported = version.as_deref().is_some_and(home::is_supported);
    let accounts = store.list().map(|(a, _)| a.len()).unwrap_or(0);
    if json {
        print_json(&json!({
            "provider": "gemini",
            "installed": bin.is_some(),
            "path": bin.as_ref().map(|p| p.display().to_string()),
            "version": version,
            "supported": supported,
            "minVersion": gemini::MIN_VERSION,
            "install": install_line(),
            "accounts": accounts,
        }));
        return Ok(());
    }
    match (&bin, &version) {
        (None, _) => println!(
            "Gemini CLI: not installed. Install it: {CMD} install ({})",
            install_line()
        ),
        (Some(path), None) => println!(
            "Gemini CLI: {} (its version could not be read)",
            path.display()
        ),
        (Some(path), Some(v)) if supported => println!("Gemini CLI {v}: {}", path.display()),
        (Some(_), Some(v)) => println!(
            "Gemini CLI {v} is too old: {AI_PROG} --provider gemini run needs {} or newer. \
             Update it: {CMD} install ({})",
            gemini::MIN_VERSION,
            install_line()
        ),
    }
    println!("Gemini accounts: {accounts}");
    let active = store.list().ok().and_then(|(_, active)| active);
    if active.is_some() {
        for w in [shell_overrides(), env_file_warnings(store)].concat() {
            println!("Note: {w}");
        }
    }
    Ok(())
}

/// The command `install` would run here, as a person would type it.
fn install_line() -> String {
    install::current().map_or_else(|| gemini::INSTALL_HINT.to_owned(), |i| i.command_line())
}

/// Install or update Gemini CLI in this terminal, then say where `gemini` is now.
fn install() -> Result<(), CommandError> {
    let installer =
        install::current().ok_or_else(|| fail(Error::General(install::needs_node())))?;
    println!("Running: {}", installer.command_line());
    install::run(&installer).map_err(fail)?;
    match home::gemini_bin() {
        Ok(bin) => {
            let version = home::gemini_version(&bin);
            let shown = version.as_deref().unwrap_or("(version unknown)");
            println!("Gemini CLI {shown} is installed: {}", bin.display());
            if version.as_deref().is_some_and(|v| !home::is_supported(v)) {
                println!(
                    "That copy is older than {} and comes first on PATH; remove it so the new one \
                     runs.",
                    gemini::MIN_VERSION
                );
            }
        }
        Err(_) => println!(
            "Installed, but `gemini` is not on this terminal's PATH yet. Open a new terminal; if it \
             is still missing, add the folder `{}` installs into to your PATH.",
            installer.command_line()
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use haryx_core::provider::gemini::Kind;

    const FIXTURE: &str = include_str!("../../../../../packages/contracts/haryx/gemini-list.json");

    fn keys(v: &Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }

    #[test]
    fn list_json_matches_the_contract() {
        let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
        let key = Account {
            num: 1,
            alias: Some("work".into()),
            credential: Kind::ApiKey,
            key_hint: Some("1234".into()),
            vertex: None,
            added_at: 0,
        };
        let vertex = Account {
            num: 2,
            alias: None,
            credential: Kind::Vertex,
            key_hint: None,
            vertex: Some(Vertex {
                project: "my-proj".into(),
                location: "us-central1".into(),
            }),
            added_at: 0,
        };
        assert_eq!(account_json(&key, Some(1)), fixture["accounts"][0]);
        assert_eq!(account_json(&vertex, Some(1)), fixture["accounts"][1]);
        assert_eq!(
            keys(&fixture),
            ["accounts", "active", "provider", "schemaVersion"]
        );
    }
}
