//! `haryx ai statusline`: live usage from Claude Code's statusline (see `haryx_core::statusline`).

use clap::{Parser, Subcommand};

use super::help::{self, p, sub_bin};
use super::{Command, Error, Invocation};

/// `statusline` verbs.
#[derive(Debug, Clone, PartialEq)]
pub enum StatuslineAction {
    Status {
        json: bool,
    },
    Install {
        json: bool,
    },
    Uninstall {
        json: bool,
    },
    /// What Claude Code runs: read its statusline input on stdin, store the usage, print a line.
    Run,
}

#[derive(Parser, Debug)]
#[command(
    name = "statusline",
    bin_name = sub_bin("statusline"),
    about = p("Read live usage from Claude Code's statusline, so the account a session runs on \
               is current without asking the usage endpoint."),
    after_help = statusline_epilog(),
    help_template = help::HELP_TEMPLATE,
    disable_help_subcommand = true,
    subcommand_value_name = "{status,install,uninstall,run}",
    subcommand_help_heading = "Actions",
)]
struct StatuslineArgs {
    /// Enable debug logging
    #[arg(long, global = true)]
    debug: bool,

    #[command(subcommand)]
    action: Option<Verb>,
}

#[derive(Subcommand, Debug)]
enum Verb {
    /// Show whether Claude Code's statusline feeds haryx (the default)
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Set Claude Code's statusline to feed haryx, keeping the one you had
    Install {
        #[arg(long)]
        json: bool,
    },
    /// Put back the statusline you had before
    Uninstall {
        #[arg(long)]
        json: bool,
    },
    /// Read Claude Code's statusline input on stdin (what Claude Code runs)
    Run,
}

fn statusline_epilog() -> String {
    p(
        "Claude Code hands its statusline the usage it reads from every response. Installed, that
statusline stores it for the session's account, then shows the statusline you had before (or
'5h 98% · 7d 79%'). A reading is kept only when it moves usage forward.

Examples:
  {ai} statusline install      feed haryx from Claude Code's statusline
  {ai} statusline status --json
  {ai} statusline uninstall    put back your own statusline",
    )
}

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    let args = StatuslineArgs::try_parse_from(
        std::iter::once(haryx_core::PROG.to_owned()).chain(rest.iter().cloned()),
    )?;
    let action = match args.action.unwrap_or(Verb::Status { json: false }) {
        Verb::Status { json } => StatuslineAction::Status { json },
        Verb::Install { json } => StatuslineAction::Install { json },
        Verb::Uninstall { json } => StatuslineAction::Uninstall { json },
        Verb::Run => StatuslineAction::Run,
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::Statusline(action),
    })
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn parse_args(argv: &[&str]) -> StatuslineAction {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        match parse(&args).unwrap().command {
            Command::Statusline(action) => action,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn definition_is_consistent() {
        StatuslineArgs::command().debug_assert();
    }

    #[test]
    fn verbs() {
        assert_eq!(parse_args(&[]), StatuslineAction::Status { json: false });
        assert_eq!(
            parse_args(&["install", "--json"]),
            StatuslineAction::Install { json: true }
        );
        assert_eq!(
            parse_args(&["uninstall"]),
            StatuslineAction::Uninstall { json: false }
        );
        assert_eq!(parse_args(&["run"]), StatuslineAction::Run);
    }
}
