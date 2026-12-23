//! `haryx ai --provider gemini …`: Gemini CLI accounts (API keys and Vertex AI projects).

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};

use super::help::{self, p};
use super::{Command, Error, Invocation};

/// What `haryx ai --provider gemini` can do. The Claude commands not listed here do not apply.
#[derive(Debug, Clone, PartialEq)]
pub enum GeminiAction {
    List,
    AddKey {
        /// `None` prompts; `-` reads stdin.
        key: Option<String>,
        alias: Option<String>,
    },
    AddVertex {
        project: String,
        location: String,
        key: Option<String>,
        alias: Option<String>,
    },
    Switch {
        account: String,
    },
    Run {
        account: Option<String>,
        args: Vec<String>,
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
    Doctor,
    Install,
}

#[derive(Parser, Debug)]
#[command(
    name = "gemini",
    bin_name = "haryx ai --provider gemini",
    about = "Gemini CLI accounts: API keys and Vertex AI projects. Personal Google sign-ins moved to \
             Antigravity CLI, so HaryX keeps keys and projects here, never a Google login.",
    after_help = p("Examples:\n  {ai} --provider gemini add-key --alias work\n  \
                    {ai} --provider gemini add-vertex --project my-proj --location us-central1\n  \
                    {ai} --provider gemini switch work\n  \
                    {ai} --provider gemini run work -- -m gemini-4-neon\n  \
                    {ai} --provider gemini usage --by model --since 7d"),
    help_template = help::HELP_TEMPLATE,
)]
struct GeminiArgs {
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
    /// List the Gemini accounts
    #[command(visible_alias = "ls")]
    List,
    /// Add a Gemini API key (prompts when no key is given; '-' reads it from stdin)
    AddKey {
        #[arg(value_name = "KEY|-")]
        key: Option<String>,
        /// A name to use instead of the account number
        #[arg(long)]
        alias: Option<String>,
    },
    /// Add a Vertex AI project (signs in with your Application Default Credentials, or an
    /// express-mode key with --key)
    AddVertex {
        #[arg(long)]
        project: String,
        #[arg(long)]
        location: String,
        /// An express-mode API key ('-' reads it from stdin)
        #[arg(long, value_name = "KEY|-")]
        key: Option<String>,
        #[arg(long)]
        alias: Option<String>,
    },
    /// Make an account the one a plain `gemini` uses (writes HaryX's lines in ~/.gemini/.env)
    Switch {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
    },
    /// Start Gemini CLI as an account, in this folder (the default account when none is named)
    Run {
        #[arg(value_name = "NUM|ALIAS")]
        account: Option<String>,
        /// Arguments passed to gemini, after --
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Name an account, or clear its name with --unset
    Alias {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        name: Option<String>,
        #[arg(long, conflicts_with = "name")]
        unset: bool,
    },
    /// Remove an account and its stored key
    #[command(visible_alias = "rm")]
    Remove {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        /// Remove it from your other machines too, when they next sync (needs sync)
        #[arg(long)]
        everywhere: bool,
    },
    /// Tokens and estimated API cost from Gemini CLI's session files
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
    /// Check that Gemini CLI is installed and new enough
    Doctor,
    /// Install or update Gemini CLI (npm when Node.js is installed, else Homebrew on macOS)
    Install,
}

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    if let Some(first) = rest.first()
        && !first.starts_with('-')
        && GeminiArgs::command().find_subcommand(first).is_none()
    {
        return Err(GeminiArgs::command().error(
            ErrorKind::InvalidSubcommand,
            format!(
                "'{first}' is not available for Gemini. Gemini accounts support: list, add-key, \
                 add-vertex, switch, run, alias, remove, usage, doctor, install"
            ),
        ));
    }
    let args = GeminiArgs::try_parse_from(
        std::iter::once(haryx_core::PROG.to_owned()).chain(rest.iter().cloned()),
    )?;
    let action = match args.action {
        Action::List => GeminiAction::List,
        Action::AddKey { key, alias } => GeminiAction::AddKey { key, alias },
        Action::AddVertex {
            project,
            location,
            key,
            alias,
        } => GeminiAction::AddVertex {
            project,
            location,
            key,
            alias,
        },
        Action::Switch { account } => GeminiAction::Switch { account },
        Action::Run { account, args } => GeminiAction::Run { account, args },
        Action::Alias {
            account,
            name,
            unset,
        } => {
            if name.is_none() && !unset {
                return Err(GeminiArgs::command().error(
                    ErrorKind::MissingRequiredArgument,
                    "give a NAME, or --unset to clear it",
                ));
            }
            GeminiAction::Alias { account, name }
        }
        Action::Remove {
            account,
            everywhere,
        } => GeminiAction::Remove {
            account,
            everywhere,
        },
        Action::Usage {
            by,
            since,
            account,
            project,
        } => GeminiAction::Usage {
            by,
            since,
            account,
            project,
        },
        Action::Doctor => GeminiAction::Doctor,
        Action::Install => GeminiAction::Install,
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::Gemini {
            action,
            json: args.json,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(argv: &[&str]) -> Result<(GeminiAction, bool), Error> {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        match parse(&args)?.command {
            Command::Gemini { action, json } => Ok((action, json)),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn definition_is_consistent() {
        GeminiArgs::command().debug_assert();
    }

    #[test]
    fn parses_each_action() {
        assert_eq!(parsed(&["install"]).unwrap().0, GeminiAction::Install);
        assert_eq!(
            parsed(&["ls", "--json"]).unwrap(),
            (GeminiAction::List, true)
        );
        assert_eq!(
            parsed(&["add-key", "-", "--alias", "work"]).unwrap().0,
            GeminiAction::AddKey {
                key: Some("-".into()),
                alias: Some("work".into())
            }
        );
        assert_eq!(
            parsed(&["run", "work", "--", "-m", "gemini-4-neon"])
                .unwrap()
                .0,
            GeminiAction::Run {
                account: Some("work".into()),
                args: vec!["-m".into(), "gemini-4-neon".into()]
            }
        );
        assert_eq!(
            parsed(&["alias", "1", "--unset"]).unwrap().0,
            GeminiAction::Alias {
                account: "1".into(),
                name: None
            }
        );
        assert!(parsed(&["alias", "1"]).is_err());
        assert!(parsed(&["add-vertex", "--project", "p"]).is_err());
    }

    #[test]
    fn claude_only_commands_say_they_do_not_apply() {
        let err = parsed(&["auto"]).unwrap_err().to_string();
        assert!(err.contains("not available for Gemini"), "{err}");
    }
}
