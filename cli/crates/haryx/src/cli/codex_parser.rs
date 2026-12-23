//! `haryx ai --provider codex …`: Codex CLI accounts (ChatGPT sign-ins and API keys).

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};

use super::help::{self, p};
use super::{Command, Error, Invocation};

/// What `haryx ai --provider codex` can do. The Claude commands not listed here do not apply.
#[derive(Debug, Clone, PartialEq)]
pub enum CodexAction {
    List,
    /// Browser (or device-code) sign-in into a staging home. `again` signs an existing slot in again.
    Add {
        alias: Option<String>,
        device: bool,
        again: Option<String>,
    },
    AddKey {
        /// `None` prompts; `-` reads stdin.
        key: Option<String>,
        alias: Option<String>,
    },
    /// Save the sign-in Codex is using now as a slot.
    Import {
        alias: Option<String>,
    },
    Switch {
        account: String,
    },
    Run {
        account: Option<String>,
        args: Vec<String>,
    },
    Handoff {
        session: String,
        account: String,
    },
    /// Recent sessions from Codex's rollouts, newest first.
    Sessions {
        limit: usize,
    },
    Alias {
        account: String,
        name: Option<String>,
    },
    Remove {
        account: String,
        everywhere: bool,
    },
    Usage {
        by: String,
        since: String,
        account: Option<String>,
        project: Option<String>,
    },
    Auto {
        on: Option<bool>,
        threshold: Option<f64>,
        api_keys: Option<bool>,
    },
    Repair,
    RestartServer,
    Doctor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum OnOff {
    On,
    Off,
}

impl OnOff {
    fn on(self) -> bool {
        self == OnOff::On
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "codex",
    bin_name = "haryx ai --provider codex",
    about = "Codex CLI accounts: ChatGPT sign-ins and API keys. A switch changes the sign-in a plain \
             `codex` uses.",
    after_help = p("Examples:\n  {ai} --provider codex add --alias home\n  \
                    {ai} --provider codex add-key --alias api\n  \
                    {ai} --provider codex switch home\n  \
                    {ai} --provider codex run work -- --model gpt-5-codex\n  \
                    {ai} --provider codex sessions --limit 5\n  \
                    {ai} --provider codex handoff 0199a1b2-... work\n  \
                    {ai} --provider codex usage --by model --since 7d"),
    help_template = help::HELP_TEMPLATE,
)]
struct CodexArgs {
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
    /// List the Codex accounts, with their 5-hour and weekly limits
    #[command(visible_alias = "ls")]
    List,
    /// Sign in to ChatGPT in the browser and save the account (`codex login` in a staging home,
    /// so the current sign-in is left alone)
    Add {
        /// A name to use instead of the account number
        #[arg(long)]
        alias: Option<String>,
        /// Sign in with a device code instead of a browser on this machine
        #[arg(long)]
        device: bool,
        /// Sign an account that was signed out in again
        #[arg(long, value_name = "NUM|ALIAS")]
        again: Option<String>,
    },
    /// Add an OpenAI API key (prompts when no key is given; '-' reads it from stdin)
    AddKey {
        #[arg(value_name = "KEY|-")]
        key: Option<String>,
        #[arg(long)]
        alias: Option<String>,
    },
    /// Save the sign-in Codex uses now as an account
    Import {
        #[arg(long)]
        alias: Option<String>,
    },
    /// Make an account the one a plain `codex` (and the IDE extension and app) uses
    Switch {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
    },
    /// Switch to an account (or let auto-switch pick), then start codex
    Run {
        #[arg(value_name = "NUM|ALIAS")]
        account: Option<String>,
        /// Arguments passed to codex, after --
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Continue a Codex session on another account: switch, then `codex resume <SESSION>`
    Handoff {
        #[arg(value_name = "SESSION")]
        session: String,
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
    },
    /// Recent Codex sessions: who ran them, and whether they hit a limit
    Sessions {
        /// How many sessions to list
        #[arg(long, default_value_t = haryx_core::provider::codex::sessions::DEFAULT_LIMIT)]
        limit: usize,
    },
    /// Name an account, or clear its name with --unset
    Alias {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        name: Option<String>,
        #[arg(long, conflicts_with = "name")]
        unset: bool,
    },
    /// Remove an account and its saved sign-in (the live sign-in is left alone)
    #[command(visible_alias = "rm")]
    Remove {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        /// Remove it from your other machines too, when they next sync (needs sync)
        #[arg(long)]
        everywhere: bool,
    },
    /// Tokens and estimated API cost from Codex's session logs
    Usage {
        /// Group by account, project, session, model or day
        #[arg(long, default_value = "account")]
        by: String,
        /// 24h, 7d, 30d, all, or a date (YYYY-MM-DD)
        #[arg(long, default_value = "30d")]
        since: String,
        #[arg(long, value_name = "NUM|ALIAS")]
        account: Option<String>,
        /// Only folders under this path
        #[arg(long)]
        project: Option<String>,
    },
    /// Show or set auto-switch: move to the account with the most left when one runs low
    Auto {
        #[arg(value_enum)]
        state: Option<OnOff>,
        /// Switch when the 5-hour or weekly window reaches this percent
        #[arg(long)]
        threshold: Option<f64>,
        /// Let API keys take over when every ChatGPT account is spent (they cost money)
        #[arg(long, value_enum, value_name = "on|off")]
        api_keys: Option<OnOff>,
    },
    /// Put the active account back if a running Codex session signed in as another one
    Repair,
    /// Restart Codex's background server so new sessions use the active account (stops sessions on it)
    RestartServer,
    /// Check Codex CLI and how it stores its sign-in
    Doctor,
}

const SUPPORTED: &str = "list, add, add-key, import, switch, run, handoff, sessions, alias, \
                         remove, usage, auto, repair, restart-server, doctor";

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    if let Some(first) = rest.first()
        && !first.starts_with('-')
        && CodexArgs::command().find_subcommand(first).is_none()
    {
        return Err(CodexArgs::command().error(
            ErrorKind::InvalidSubcommand,
            format!("'{first}' is not available for Codex. Codex accounts support: {SUPPORTED}"),
        ));
    }
    let args = CodexArgs::try_parse_from(
        std::iter::once(haryx_core::PROG.to_owned()).chain(rest.iter().cloned()),
    )?;
    let action = match args.action {
        Action::List => CodexAction::List,
        Action::Add {
            alias,
            device,
            again,
        } => CodexAction::Add {
            alias,
            device,
            again,
        },
        Action::AddKey { key, alias } => CodexAction::AddKey { key, alias },
        Action::Import { alias } => CodexAction::Import { alias },
        Action::Switch { account } => CodexAction::Switch { account },
        Action::Run { account, args } => CodexAction::Run { account, args },
        Action::Handoff { session, account } => CodexAction::Handoff { session, account },
        Action::Sessions { limit } => CodexAction::Sessions { limit },
        Action::Alias {
            account,
            name,
            unset,
        } => {
            if name.is_none() && !unset {
                return Err(CodexArgs::command().error(
                    ErrorKind::MissingRequiredArgument,
                    "give a NAME, or --unset to clear it",
                ));
            }
            CodexAction::Alias { account, name }
        }
        Action::Remove {
            account,
            everywhere,
        } => CodexAction::Remove {
            account,
            everywhere,
        },
        Action::Usage {
            by,
            since,
            account,
            project,
        } => CodexAction::Usage {
            by,
            since,
            account,
            project,
        },
        Action::Auto {
            state,
            threshold,
            api_keys,
        } => CodexAction::Auto {
            on: state.map(OnOff::on),
            threshold,
            api_keys: api_keys.map(OnOff::on),
        },
        Action::Repair => CodexAction::Repair,
        Action::RestartServer => CodexAction::RestartServer,
        Action::Doctor => CodexAction::Doctor,
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::Codex {
            action,
            json: args.json,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(argv: &[&str]) -> Result<(CodexAction, bool), Error> {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        match parse(&args)?.command {
            Command::Codex { action, json } => Ok((action, json)),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn definition_is_consistent() {
        CodexArgs::command().debug_assert();
    }

    #[test]
    fn parses_each_action() {
        assert_eq!(
            parsed(&["ls", "--json"]).unwrap(),
            (CodexAction::List, true)
        );
        assert_eq!(
            parsed(&["add", "--device", "--alias", "home"]).unwrap().0,
            CodexAction::Add {
                alias: Some("home".into()),
                device: true,
                again: None
            }
        );
        assert_eq!(
            parsed(&["add-key", "-"]).unwrap().0,
            CodexAction::AddKey {
                key: Some("-".into()),
                alias: None
            }
        );
        assert_eq!(
            parsed(&["run", "work", "--", "--model", "gpt-5"])
                .unwrap()
                .0,
            CodexAction::Run {
                account: Some("work".into()),
                args: vec!["--model".into(), "gpt-5".into()]
            }
        );
        assert_eq!(
            parsed(&["handoff", "0199-sess", "2"]).unwrap().0,
            CodexAction::Handoff {
                session: "0199-sess".into(),
                account: "2".into()
            }
        );
        assert_eq!(
            parsed(&["auto", "on", "--threshold", "90", "--api-keys", "off"])
                .unwrap()
                .0,
            CodexAction::Auto {
                on: Some(true),
                threshold: Some(90.0),
                api_keys: Some(false)
            }
        );
        assert_eq!(
            parsed(&["auto"]).unwrap().0,
            CodexAction::Auto {
                on: None,
                threshold: None,
                api_keys: None
            }
        );
        assert_eq!(
            parsed(&["sessions", "--json", "--limit", "5"]).unwrap(),
            (CodexAction::Sessions { limit: 5 }, true)
        );
        assert_eq!(
            parsed(&["sessions"]).unwrap().0,
            CodexAction::Sessions { limit: 20 }
        );
        assert!(parsed(&["sessions", "--limit", "x"]).is_err());
        assert!(parsed(&["alias", "1"]).is_err());
        assert!(parsed(&["handoff", "x"]).is_err());
    }

    #[test]
    fn claude_only_commands_say_they_do_not_apply() {
        for verb in ["wake", "login", "sync", "profile"] {
            let err = parsed(&[verb]).unwrap_err().to_string();
            assert!(err.contains("not available for Codex"), "{verb}: {err}");
        }
    }
}
