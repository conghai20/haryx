//! `haryx ai --provider antigravity …`: Antigravity CLI accounts (personal Google sign-ins).

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};

use super::help::{self, p};
use super::{Command, Error, Invocation};

#[derive(Debug, Clone, PartialEq)]
pub enum AntigravityAction {
    List,
    /// Register an account, then sign in to it in agy.
    Add {
        alias: Option<String>,
    },
    /// Open agy in the account's profile to sign in (again); with `until_signed_in`, end agy once
    /// the sign-in is saved.
    Login {
        account: String,
        until_signed_in: bool,
    },
    /// No account: the one with the most quota left, when `auto` is on.
    Run {
        account: Option<String>,
        args: Vec<String>,
    },
    /// Turn "Run picks most quota" on or off; none prints whether it is on.
    Auto {
        on: Option<bool>,
    },
    Alias {
        account: String,
        name: Option<String>,
    },
    Remove {
        account: String,
        everywhere: bool,
    },
    /// Quota of every signed-in account (or one).
    Usage {
        account: Option<String>,
    },
    Doctor,
    Install,
}

#[derive(Parser, Debug)]
#[command(
    name = "antigravity",
    bin_name = "haryx ai --provider antigravity",
    about = "Antigravity CLI accounts: personal Google sign-ins (Free, Google One AI Pro and Ultra), \
             each in its own agy profile. HaryX never reads or copies the Google sign-in.",
    after_help = p("Examples:\n  {ai} --provider antigravity add --alias personal\n  \
                    {ai} --provider antigravity run personal\n  \
                    {ai} --provider antigravity auto on\n  \
                    {ai} --provider antigravity usage"),
    help_template = help::HELP_TEMPLATE,
)]
struct AntigravityArgs {
    #[command(subcommand)]
    action: Action,
    /// Print JSON
    #[arg(long, global = true)]
    json: bool,
    /// Enable debug logging
    #[arg(long, global = true)]
    debug: bool,
}

#[derive(Subcommand, Debug)]
enum Action {
    /// List the Antigravity accounts
    #[command(visible_alias = "ls")]
    List,
    /// Add an account: opens agy in a new profile, where you sign in with Google
    Add {
        /// A name to use instead of the account number
        #[arg(long)]
        alias: Option<String>,
    },
    /// Sign in to an account again (opens agy in its profile)
    Login {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        /// Start signed out and end agy once the Google sign-in is saved (the apps' sign-in window)
        #[arg(long)]
        until_signed_in: bool,
    },
    /// Start Antigravity CLI as an account, in this folder (no account: the one with the most quota
    /// left, when `auto` is on)
    Run {
        #[arg(value_name = "NUM|ALIAS")]
        account: Option<String>,
        /// Arguments passed to agy, after --
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Run picks most quota: a run without an account uses the signed-in one with the most quota
    /// left. agy has no active account, so nothing is switched; a session already running keeps its account
    Auto {
        #[arg(value_parser = ["on", "off"])]
        state: Option<String>,
    },
    /// Name an account, or clear its name with --unset
    Alias {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        name: Option<String>,
        #[arg(long, conflicts_with = "name")]
        unset: bool,
    },
    /// Remove an account and its profile (sign-in, conversations, settings)
    #[command(visible_alias = "rm")]
    Remove {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        /// Remove it from your other machines too, when they next sync (needs sync)
        #[arg(long)]
        everywhere: bool,
    },
    /// Quota left per account, from `agy usage`
    Usage {
        #[arg(value_name = "NUM|ALIAS")]
        account: Option<String>,
    },
    /// Check that Antigravity CLI is installed and new enough
    Doctor,
    /// Install Antigravity CLI (Homebrew on a Mac that has it, else Google's installer)
    Install,
}

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    if let Some(first) = rest.first()
        && !first.starts_with('-')
        && AntigravityArgs::command().find_subcommand(first).is_none()
    {
        return Err(AntigravityArgs::command().error(
            ErrorKind::InvalidSubcommand,
            format!(
                "'{first}' is not available for Antigravity. Antigravity accounts support: list, \
                 add, login, run, auto, alias, remove, usage, doctor, install"
            ),
        ));
    }
    let args = AntigravityArgs::try_parse_from(
        std::iter::once(haryx_core::PROG.to_owned()).chain(rest.iter().cloned()),
    )?;
    let action = match args.action {
        Action::List => AntigravityAction::List,
        Action::Add { alias } => AntigravityAction::Add { alias },
        Action::Login {
            account,
            until_signed_in,
        } => AntigravityAction::Login {
            account,
            until_signed_in,
        },
        Action::Run { account, args } => AntigravityAction::Run { account, args },
        Action::Auto { state } => AntigravityAction::Auto {
            on: state.map(|s| s == "on"),
        },
        Action::Alias {
            account,
            name,
            unset,
        } => {
            if name.is_none() && !unset {
                return Err(AntigravityArgs::command().error(
                    ErrorKind::MissingRequiredArgument,
                    "give a NAME, or --unset to clear it",
                ));
            }
            AntigravityAction::Alias { account, name }
        }
        Action::Remove {
            account,
            everywhere,
        } => AntigravityAction::Remove {
            account,
            everywhere,
        },
        Action::Usage { account } => AntigravityAction::Usage { account },
        Action::Doctor => AntigravityAction::Doctor,
        Action::Install => AntigravityAction::Install,
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::Antigravity {
            action,
            json: args.json,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(argv: &[&str]) -> Result<(AntigravityAction, bool), Error> {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        match parse(&args)?.command {
            Command::Antigravity { action, json } => Ok((action, json)),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn definition_is_consistent() {
        AntigravityArgs::command().debug_assert();
    }

    #[test]
    fn parses_each_action() {
        assert_eq!(
            parsed(&["ls", "--json"]).unwrap(),
            (AntigravityAction::List, true)
        );
        assert_eq!(
            parsed(&["add", "--alias", "me"]).unwrap().0,
            AntigravityAction::Add {
                alias: Some("me".into())
            }
        );
        assert_eq!(
            parsed(&["run", "me", "--", "-c"]).unwrap().0,
            AntigravityAction::Run {
                account: Some("me".into()),
                args: vec!["-c".into()]
            }
        );
        assert_eq!(
            parsed(&["login", "2"]).unwrap().0,
            AntigravityAction::Login {
                account: "2".into(),
                until_signed_in: false
            }
        );
        assert_eq!(
            parsed(&["login", "2", "--until-signed-in"]).unwrap().0,
            AntigravityAction::Login {
                account: "2".into(),
                until_signed_in: true
            }
        );
        assert_eq!(
            parsed(&["run"]).unwrap().0,
            AntigravityAction::Run {
                account: None,
                args: vec![]
            }
        );
        assert_eq!(
            parsed(&["auto", "on"]).unwrap().0,
            AntigravityAction::Auto { on: Some(true) }
        );
        assert_eq!(
            parsed(&["auto"]).unwrap().0,
            AntigravityAction::Auto { on: None }
        );
        assert!(parsed(&["auto", "maybe"]).is_err());
        assert_eq!(
            parsed(&["alias", "1", "--unset"]).unwrap().0,
            AntigravityAction::Alias {
                account: "1".into(),
                name: None
            }
        );
        assert_eq!(
            parsed(&["usage"]).unwrap().0,
            AntigravityAction::Usage { account: None }
        );
        assert_eq!(parsed(&["install"]).unwrap().0, AntigravityAction::Install);
        assert!(parsed(&["alias", "1"]).is_err());
        assert!(parsed(&["switch", "1"]).is_err());
    }
}
