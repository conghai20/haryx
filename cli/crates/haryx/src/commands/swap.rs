//! `haryx ai --provider grok|copilot|zed|kiro …`: the command side of [`haryx_core::provider::swap`].
//! No token is ever printed: JSON carries the contract's fields only (`accounts-<id>.json`).

use haryx_core::Error;
use haryx_core::json_output::error_envelope;
use haryx_core::paths::PathEnv;
use haryx_core::provider::Provider;
use haryx_core::provider::swap::add::{self, AddOptions, Added, SystemSignIn};
use haryx_core::provider::swap::app::SystemApps;
use haryx_core::provider::swap::autoswitch;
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
        SwapAction::AddKey { stdin, .. } => {
            let question = format!("{} API key: ", provider.label());
            Some(gemini::read_key(stdin.then_some("-"), &question)?)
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
        SwapAction::Remove {
            account,
            everywhere,
        } => {
            if *everywhere {
                let num = store.find(account)?.num;
                super::sync::remove_everywhere(swap.tool.provider().name(), &num.to_string())?;
            }
            let a = store.remove(account)?;
            if json {
                let id = swap.tool.provider().name();
                print_json(&json!({"schemaVersion": 1, "removed": a.num, "provider": id}));
            } else {
                println!("Removed {label} account {} ({}).", a.num, name(&a));
                super::sync::print_everywhere(*everywhere);
            }
            Ok(())
        }
        SwapAction::Auto { on, threshold } => auto(store, *on, *threshold, json),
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

/// `list --json`'s payload, after keeping a sign-in the running tool rotated and applying
/// auto-switch to what it read (as Codex's `list` does). The switch message goes to stderr.
fn payload(swap: Swap<'_>) -> haryx_core::Result<Value> {
    if let Err(e) = switch::settle(swap) {
        log::debug!("settle before list: {e}");
    }
    let provider = swap.tool.provider();
    let (accounts, _) = swap.store.list()?;
    let usage = listing::read_usage(swap.store, swap.tool, &accounts);
    let now = jiff::Timestamp::now().as_second();
    match autoswitch::check(swap, &usage, now) {
        Ok(Some((decision, _))) => eprintln!("{}", autoswitch::message(provider, &decision)),
        Ok(None) => {}
        // A switch that could not happen never fails the list; the next look tries again.
        Err(e) => eprintln!("{} auto-switch did not switch: {e}", provider.label()),
    }
    let (accounts, active) = swap.store.list()?;
    let view = ListView {
        provider,
        active,
        follows: swap.tool.follows(),
        usage: &usage,
        auto: auto_settings(swap.store),
    };
    Ok(listing::list_json(&accounts, &view))
}

/// The auto-switch settings `list --json` carries: Grok and Copilot only.
fn auto_settings(store: &SwapStore) -> Option<autoswitch::Settings> {
    autoswitch::supported(store.provider()).then(|| store.settings().unwrap_or_default())
}

/// `auto [on|off] [--threshold N]`: show or set the policy. Turning it on installs the background
/// agent, so it works with HaryX closed (as Codex's does).
fn auto(
    store: &SwapStore,
    on: Option<bool>,
    threshold: Option<f64>,
    json: bool,
) -> haryx_core::Result<()> {
    let provider = store.provider();
    let mut settings = store.settings()?;
    if let Some(on) = on {
        settings.auto_switch = on;
    }
    if let Some(t) = threshold {
        if !t.is_finite() || !autoswitch::THRESHOLD_RANGE.contains(&t) {
            return Err(Error::Validation(format!(
                "threshold must be between 50 and 100, got {t}"
            )));
        }
        settings.threshold = t;
    }
    if on.is_some() || threshold.is_some() {
        store.set_settings(settings.clone())?;
    }
    if on == Some(true) {
        match super::wake::ensure_agent() {
            Ok(Some(path)) if !json => {
                println!("Installed the background agent: {}", path.display())
            }
            Ok(_) => {}
            Err(e) => eprintln!(
                "Auto-switch is on, but the background agent could not be installed ({}); it runs \
                 only while HaryX or a haryx command looks.",
                e.message
            ),
        }
    }
    if json {
        print_json(&json!({
            "schemaVersion": 1,
            "provider": provider.name(),
            "autoSwitch": settings.auto_switch,
            "threshold": settings.threshold,
        }));
    } else {
        println!(
            "{} auto-switch: {} at {:.0}%.",
            provider.label(),
            if settings.auto_switch { "on" } else { "off" },
            settings.threshold
        );
    }
    Ok(())
}

/// The wake agent's minute for Grok and Copilot: auto-switch while it is on. Returns what to tell
/// the user; a failure is logged, never fatal.
pub(super) fn background_notes(now: i64) -> Vec<String> {
    let Ok(env) = PathEnv::from_process() else {
        return Vec::new();
    };
    [Provider::Grok, Provider::Copilot, Provider::Kiro]
        .into_iter()
        .flat_map(|provider| {
            let pass = SwapStore::from_env(&env, provider).and_then(|store| {
                let tool = open_tool(provider, &env)?;
                let swap = Swap {
                    store: &store,
                    tool: tool.as_ref(),
                    apps: &SystemApps,
                };
                autoswitch::background(swap, now)
            });
            pass.unwrap_or_else(|e| {
                log::warn!("wake: {} auto-switch: {e}", provider.label());
                Vec::new()
            })
        })
        .collect()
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
            auto: None,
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
