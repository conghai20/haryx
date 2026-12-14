//! `haryx ai --provider grok|copilot|zed …`: the command side of [`haryx_core::provider::swap`].
//! No token is ever printed: JSON carries the contract's fields only (`accounts-<id>.json`).

use haryx_core::Error;
use haryx_core::json_output::error_envelope;
use haryx_core::paths::PathEnv;
use haryx_core::provider::Provider;
use haryx_core::provider::swap::add::{self, AddOptions, Added, SystemSignIn};
use haryx_core::provider::swap::app::SystemApps;
use haryx_core::provider::swap::listing::{self, ListView};
use haryx_core::provider::swap::switch::{self, Capture, Swap, SwitchOptions, Switched};
use haryx_core::provider::swap::{Account, SwapStore, Tool, tool_for};
use serde_json::{Value, json};

use super::profile_view::print_json;
use super::{CommandError, gemini, guard};
use crate::cli::SwapAction;

/// `appRunning` exits 3, so a script (or an app) can tell it from other failures.
const APP_RUNNING_EXIT: u8 = 3;

pub fn run(provider: Provider, action: &SwapAction, json: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    // Read a key before anything else: the prompt must not run under the store's locks.
    let key = match action {
        SwapAction::AddKey { key, .. } => {
            let question = format!("{} API key: ", provider.label());
            Some(gemini::read_key(key.as_deref(), &question)?)
        }
        _ => None,
    };
    let env = PathEnv::from_process().map_err(|e| failure(e, json))?;
    let store = SwapStore::from_env(&env, provider).map_err(|e| failure(e, json))?;
    let tool = open_tool(provider, &env).map_err(|e| failure(e, json))?;
    let swap = Swap {
        store: &store,
        tool: tool.as_ref(),
        apps: &SystemApps,
    };
    act(swap, action, key.as_deref(), json).map_err(|e| failure(e, json))
}

fn open_tool(provider: Provider, env: &PathEnv) -> haryx_core::Result<Box<dyn Tool>> {
    tool_for(provider, env).unwrap_or_else(|| {
        Err(Error::Validation(format!(
            "{} is not a swap provider",
            provider.name()
        )))
    })
}

fn act(
    swap: Swap<'_>,
    action: &SwapAction,
    key: Option<&str>,
    json: bool,
) -> haryx_core::Result<()> {
    let now = jiff::Timestamp::now().as_second();
    let (store, label) = (swap.store, swap.tool.provider().label());
    match action {
        SwapAction::List => list(swap, json),
        SwapAction::Add { alias, reopen } => {
            let opts = AddOptions {
                alias: alias.clone(),
                into: None,
                reopen: *reopen,
                now,
            };
            sign_in(swap, &opts, json)
        }
        SwapAction::Login { account, reopen } => {
            let into = Some(store.find(account)?.num);
            sign_in(
                swap,
                &AddOptions {
                    alias: None,
                    into,
                    reopen: *reopen,
                    now,
                },
                json,
            )
        }
        SwapAction::AddKey { alias, .. } => {
            let key = key.unwrap_or_default();
            let (a, _) = add::add_key(swap, key, alias.as_deref(), now)?;
            report(
                store,
                &a,
                json,
                &format!("Saved {} as account {}.", name(&a), a.num),
            );
            Ok(())
        }
        SwapAction::Switch { account, reopen } => {
            let done = switch::switch(
                swap,
                account,
                SwitchOptions {
                    reopen: *reopen,
                    now,
                },
            )?;
            switched(swap.tool.provider(), &done, json);
            Ok(())
        }
        SwapAction::Remove { account } => {
            let a = store.remove(account)?;
            if json {
                let id = swap.tool.provider().name();
                print_json(&json!({"schemaVersion": 1, "removed": a.num, "provider": id}));
            } else {
                println!("Removed {label} account {} ({}).", a.num, name(&a));
            }
            Ok(())
        }
        SwapAction::Alias {
            account,
            name: alias,
        } => {
            let a = store.set_alias(account, alias.as_deref())?;
            report(
                store,
                &a,
                json,
                &format!("{label} account {} is {}.", a.num, slot_name(&a)),
            );
            Ok(())
        }
    }
}

/// An error as text, or as the JSON envelope with `--json`. `appRunning` exits 3.
fn failure(err: Error, json: bool) -> CommandError {
    let exit_code = if matches!(err, Error::AppRunning { .. }) {
        APP_RUNNING_EXIT
    } else {
        1
    };
    if json {
        print_json(&error_envelope(&err));
        return CommandError::silent(exit_code);
    }
    CommandError {
        message: format!("Error: {err}"),
        exit_code,
    }
}

fn name(a: &Account) -> String {
    a.email.clone().unwrap_or_else(|| a.identity.clone())
}

fn slot_name(a: &Account) -> String {
    a.alias.clone().unwrap_or_else(|| format!("#{}", a.num))
}

fn list(swap: Swap<'_>, json: bool) -> haryx_core::Result<()> {
    let payload = payload(swap)?;
    // The accounts contract has no warnings field, so they go to stderr in both modes.
    for w in swap.tool.warnings() {
        eprintln!("Warning: {w}");
    }
    if json {
        print_json(&payload);
    } else {
        print_text(swap.tool, &payload);
    }
    Ok(())
}

/// `list --json`'s payload, after keeping a sign-in the running tool rotated.
fn payload(swap: Swap<'_>) -> haryx_core::Result<Value> {
    if let Err(e) = switch::settle(swap) {
        log::debug!("settle before list: {e}");
    }
    let (accounts, active) = swap.store.list()?;
    let usage = listing::read_usage(swap.store, swap.tool, &accounts);
    let view = ListView {
        provider: swap.tool.provider(),
        active,
        follows: swap.tool.follows(),
        usage: &usage,
    };
    Ok(listing::list_json(&accounts, &view))
}

/// The warnings of every swap tool this build has (Copilot: a token in the environment), for
/// `doctor`. A tool that cannot be built here has none.
pub(super) fn tool_warnings() -> Vec<(Provider, String)> {
    let Ok(env) = PathEnv::from_process() else {
        return Vec::new();
    };
    Provider::ALL
        .into_iter()
        .filter_map(|p| Some((p, tool_for(p, &env)?.ok()?)))
        .flat_map(|(p, tool)| tool.warnings().into_iter().map(move |w| (p, w)))
        .collect()
}

/// `list --json`'s payload for `haryx ai accounts`.
pub(super) fn list_payload(provider: Provider) -> Result<Value, String> {
    let env = PathEnv::from_process().map_err(|e| e.to_string())?;
    let store = SwapStore::from_env(&env, provider).map_err(|e| e.to_string())?;
    let tool = tool_for(provider, &env)
        .ok_or_else(|| "not a swap provider".to_owned())?
        .map_err(|e| e.to_string())?;
    let swap = Swap {
        store: &store,
        tool: tool.as_ref(),
        apps: &SystemApps,
    };
    payload(swap).map_err(|e| e.to_string())
}

fn print_text(tool: &dyn Tool, payload: &Value) {
    let accounts = payload["accounts"].as_array().cloned().unwrap_or_default();
    if accounts.is_empty() {
        println!(
            "No {} accounts yet. Add one: {} --provider {} add",
            tool.provider().label(),
            haryx_core::AI_PROG,
            tool.provider().name()
        );
        return;
    }
    for a in &accounts {
        let mark = if a["active"].as_bool() == Some(true) {
            "*"
        } else {
            " "
        };
        let who = a["email"].as_str().unwrap_or("(unknown)");
        let alias = a["alias"]
            .as_str()
            .map(|s| format!(" [{s}]"))
            .unwrap_or_default();
        let plan = a["plan"]
            .as_str()
            .map(|s| format!("  {s}"))
            .unwrap_or_default();
        let out = if a["signedIn"].as_bool() == Some(false) {
            "  (signed out)"
        } else {
            ""
        };
        println!("{mark} {}. {who}{alias}{plan}{out}", a["num"]);
        for w in a["usage"]["windows"].as_array().into_iter().flatten() {
            println!(
                "     {}: {}% used",
                w["kind"].as_str().unwrap_or("?"),
                w["utilization"]
            );
        }
    }
}

fn sign_in(swap: Swap<'_>, opts: &AddOptions, json: bool) -> haryx_core::Result<()> {
    let runner = SystemSignIn {
        apps: swap.apps,
        app: swap.tool.app(),
    };
    if !json {
        println!(
            "Signing in to {}. Cancel to put the current account back.",
            swap.tool.provider().label()
        );
    }
    match add::add(swap, &runner, opts)? {
        Added::Saved {
            account, capture, ..
        } => {
            note_capture(&capture, json);
            let text = format!("Signed in {} as account {}.", name(&account), account.num);
            report(swap.store, &account, json, &text);
            Ok(())
        }
        Added::Cancelled { timed_out } => {
            let why = if timed_out {
                "timed out"
            } else {
                "was cancelled"
            };
            let message = format!("The sign-in {why}; the previous account is back.");
            if json {
                print_json(&json!({"schemaVersion": 1, "cancelled": true, "timedOut": timed_out}));
                Ok(())
            } else {
                Err(Error::Validation(message))
            }
        }
    }
}

fn note_capture(capture: &Capture, json: bool) {
    if json {
        return;
    }
    match capture {
        Capture::SavedNew(a) => println!("Kept the sign-in that was live as account {}.", a.num),
        Capture::BackedUp(path) => println!("Copied an unreadable sign-in to {}.", path.display()),
        _ => {}
    }
}

fn report(store: &SwapStore, a: &Account, json: bool, text: &str) {
    if json {
        let active = store.list().map(|(_, active)| active).unwrap_or(None);
        let empty = Default::default();
        let view = ListView {
            provider: store.provider(),
            active,
            follows: &[],
            usage: &empty,
        };
        print_json(&json!({"schemaVersion": 1, "account": listing::account_json(a, &view)}));
    } else {
        println!("{text}");
    }
}

fn switched(provider: Provider, done: &Switched, json: bool) {
    if json {
        print_json(&json!({
            "schemaVersion": 1,
            "provider": provider.name(),
            "active": done.account.num,
            "previous": done.previous,
            "savedNew": match &done.capture { Capture::SavedNew(a) => Some(a.num), _ => None },
            "reopened": done.reopened.as_ref().map(|a| a.name),
            "runningCli": done.running_cli,
        }));
        return;
    }
    note_capture(&done.capture, false);
    println!(
        "Switched {} to account {} ({}).",
        provider.label(),
        done.account.num,
        name(&done.account)
    );
    if let Some(app) = &done.reopened {
        println!("Reopened {}.", app.name);
    }
    if !done.running_cli.is_empty() {
        println!(
            "Running {} sessions keep the old account until you restart them.",
            provider.label()
        );
    }
}
