//! Routes a parsed [`Command`] to its implementation.

mod account;
pub(crate) mod accounts;
mod antigravity;
mod auto;
mod brain;
mod ci;
mod codex;
mod config;
mod desktop;
#[cfg(any(target_os = "macos", windows))]
mod desktop_open;
mod doctor;
mod feed;
mod gemini;
mod guard;
mod listing;
mod privacy;
mod profile;
mod profile_agents;
mod profile_share;
mod profile_skill;
mod profile_view;
mod sessions;
mod statusline;
mod swap;
mod sync;
mod team;
mod upgrade;
mod usage;
mod wake;

use std::fmt;

use haryx_core::{AI_PROG, PROG};

use crate::cli::Command;

pub use profile_agents::AgentsQuery;
pub use profile_share::ShareQuery;

/// A command that could not complete: the message for stderr and the process exit code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    pub message: String,
    pub exit_code: u8,
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

impl CommandError {
    /// A failure whose output the command already printed (e.g. a `--json` error envelope on stdout):
    /// only the exit code remains.
    pub fn silent(exit_code: u8) -> Self {
        CommandError {
            message: String::new(),
            exit_code,
        }
    }
}

/// Run one command.
pub fn dispatch(command: Command, debug: bool) -> Result<(), CommandError> {
    match command {
        Command::Config { json, action } => config::run(json, &action),
        Command::List { token_status, json } => listing::list(token_status, json, debug),
        Command::Status { json } => listing::status(json, debug),
        Command::Switch {
            strategy,
            model,
            json,
        } => listing::switch(strategy, model.as_deref(), json, debug),
        Command::SwitchTo {
            target,
            json,
            force,
        } => listing::switch_to(&target, json, force, debug),
        Command::Add { slot, alias } => accounts::add(slot, alias.as_deref(), debug),
        Command::AddToken { token, email, slot } => {
            accounts::add_token(token.as_deref(), email.as_deref(), slot, debug)
        }
        Command::Remove {
            account,
            everywhere,
        } => accounts::remove(&account, everywhere, debug),
        Command::Purge => accounts::purge(debug),
        Command::Export {
            path,
            account,
            full,
        } => accounts::export(&path, account.as_deref(), full, debug),
        Command::Import { source, force } => accounts::import(&source, force, debug),
        Command::ImportUsage { path, hold_seconds } => {
            accounts::import_usage(&path, hold_seconds, debug)
        }
        Command::Alias(setting) => accounts::alias(&setting, debug),
        Command::Group(setting) => accounts::group(&setting, debug),
        Command::Threshold(setting) => accounts::threshold(&setting, debug),
        Command::Priority(setting) => accounts::priority(&setting, debug),
        Command::Swap { first, second } => accounts::swap(&first, &second, debug),
        Command::Move { account, slot } => accounts::move_account(&account, &slot, debug),
        Command::Login(opts) => accounts::login(&opts, debug),
        Command::Account(action) => account::run(&action),
        Command::Sync(action) => sync::run(&action, debug),
        Command::Team(action) => team::run(&action, debug),
        Command::Brain(action) => brain::run(&action, debug),
        Command::Profile(action) => profile::run(&action, debug),
        Command::Wake(action) => wake::run(&action, debug),
        Command::Ci(action) => ci::run(&action, debug),
        Command::Statusline(action) => statusline::run(&action, debug),
        Command::Desktop(action) => desktop::run(&action, debug),
        Command::Doctor { json, fix } => doctor::run(json, fix, debug),
        Command::Sessions { json } => sessions::run(json, debug),
        Command::Usage { action, json } => usage::run(&action, json, debug),
        Command::SessionsContinue {
            session,
            to,
            json,
            no_launch,
        } => sessions::continue_session(&session, &to, json, no_launch, debug),
        Command::Map { account, path } => accounts::map(account.as_deref(), path.as_deref(), debug),
        Command::Unmap { path } => accounts::unmap(path.as_deref(), debug),
        Command::Unclaimed { purge, json } => accounts::unclaimed(purge.as_deref(), json, debug),
        Command::Disable { account } => accounts::set_disabled(&account, true, debug),
        Command::Enable { account } => accounts::set_disabled(&account, false, debug),
        Command::Run(opts) => accounts::run(&opts, debug),
        Command::Auto(opts) => auto::run(&opts, debug),
        Command::Upgrade {
            check,
            json,
            refresh,
            download_app,
        } => upgrade::run(check, json, refresh, download_app.as_deref()),
        Command::Gemini { action, json } => gemini::run(&action, json),
        Command::Antigravity { action, json } => antigravity::run(&action, json),
        Command::Codex { action, json } => codex::run(&action, json),
        Command::SwapProvider {
            provider,
            action,
            json,
        } => swap::run(provider, &action, json),
        Command::Accounts { only, json } => feed::run(&only, json, debug),
        Command::Tui => tui(false, debug),
        Command::Watch => tui(true, debug),
    }
}

/// `tui` / `watch`: the interactive dashboard over a real terminal.
fn tui(start_watch: bool, debug: bool) -> Result<(), CommandError> {
    use std::io::IsTerminal;
    guard::refuse_root()?;
    if !std::io::stdout().is_terminal() {
        return Err(CommandError {
            message: format!("{PROG}: the dashboard needs a terminal; try '{AI_PROG} list'"),
            exit_code: 1,
        });
    }
    let switcher = open_switcher(debug)?;
    accounts::offer_cswap_import(&switcher, false);
    crate::tui::run(&switcher, start_watch).map_err(|e| CommandError {
        message: format!("{PROG}: terminal error: {e}"),
        exit_code: 1,
    })
}

fn open_switcher(debug: bool) -> Result<haryx_core::switcher::Switcher, CommandError> {
    haryx_core::switcher::Switcher::from_process(debug).map_err(|err| {
        haryx_core::printer::error(&format!("Error: {err}"));
        CommandError::silent(1)
    })
}
