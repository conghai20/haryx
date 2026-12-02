//! `haryx ai statusline`: the command side of [`haryx_core::statusline`].

use std::io::Read;

use haryx_core::statusline::{self, Installed};
use haryx_core::switcher::Switcher;
use serde_json::{Value, json};

use super::CommandError;
use super::accounts::fail;
use super::profile_view::print_json;
use crate::cli::StatuslineAction;

pub fn run(action: &StatuslineAction, debug: bool) -> Result<(), CommandError> {
    if *action == StatuslineAction::Run {
        feed(debug);
        return Ok(());
    }
    let switcher = Switcher::from_process(debug).map_err(fail)?;
    let (installed, json) = match action {
        StatuslineAction::Status { json } => (statusline::status(&switcher), *json),
        StatuslineAction::Install { json } => (statusline::install(&switcher), *json),
        StatuslineAction::Uninstall { json } => (statusline::uninstall(&switcher), *json),
        StatuslineAction::Run => unreachable!("handled above"),
    };
    let installed = installed.map_err(fail)?;
    if json {
        print_json(&to_json(&installed));
    } else {
        print_human(action, &installed);
    }
    Ok(())
}

fn to_json(i: &Installed) -> Value {
    json!({
        "installed": i.installed,
        "settings": i.settings.to_string_lossy(),
        "command": i.command,
        "previous": i.previous,
    })
}

fn print_human(action: &StatuslineAction, i: &Installed) {
    let settings = i.settings.display();
    match (action, i.installed) {
        (StatuslineAction::Install { .. }, true) => {
            println!("Claude Code's statusline now feeds haryx ({settings}).");
            if let Some(prev) = &i.previous {
                println!("It still shows your statusline: {prev}");
            }
            println!("Running sessions pick it up on their next update.");
        }
        (StatuslineAction::Uninstall { .. }, false) => {
            println!("Claude Code's statusline no longer feeds haryx ({settings}).");
        }
        (_, true) => {
            println!("On: Claude Code's statusline feeds haryx ({settings}).");
            if let Some(prev) = &i.previous {
                println!("Your statusline, still shown: {prev}");
            }
        }
        (_, false) => {
            println!("Off: Claude Code's statusline does not feed haryx ({settings}).");
            if let Some(cmd) = &i.command {
                println!("Its statusline is your own: {cmd}");
            }
        }
    }
}

/// What Claude Code runs. Prints the statusline whatever happens, and never fails: an error here
/// would show in every session's status bar.
fn feed(debug: bool) {
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    let input: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let switcher = Switcher::from_process(debug).ok();
    let fed = switcher
        .as_ref()
        .map(|s| statusline::feed(s, &input))
        .and_then(|r| {
            r.map_err(|e| log::debug!("statusline: usage not stored: {e}"))
                .ok()
        });
    let account = fed.and_then(|f| f.account);
    let previous = switcher.as_ref().and_then(statusline::previous_command);
    let cwd = input
        .get("workspace")
        .and_then(|w| w.get("current_dir"))
        .or_else(|| input.get("cwd"))
        .and_then(Value::as_str)
        .map(std::path::PathBuf::from);
    let line = previous
        .and_then(|cmd| statusline::run_previous(&cmd, &text, cwd.as_deref()))
        .unwrap_or_else(|| statusline::default_line(&input, account.as_deref()));
    print!("{line}");
}
