//! `haryx ai --provider grok|copilot|zed|kiro …`: the accounts of the tools whose one live sign-in
//! HaryX swaps ([`haryx_core::provider::swap`]).

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use haryx_core::provider::Provider;

use super::help::{self, p};
use super::{Command, Error, Invocation};

/// What `haryx ai --provider <grok|copilot|zed|kiro>` can do.
#[derive(Debug, Clone, PartialEq)]
pub enum SwapAction {
    List,
    /// Park the current sign-in, run the tool's own sign-in, keep the new account.
    Add {
        alias: Option<String>,
        reopen: bool,
    },
    /// Grok only: save an API key, read from stdin (`-`, `--stdin`) or a prompt; never from the
    /// command line, where it would land in shell history and the process list.
    AddKey {
        stdin: bool,
        alias: Option<String>,
    },
    Switch {
        account: String,
        reopen: bool,
    },
    /// Sign a slot in again (must be the same account).
    Login {
        account: String,
        reopen: bool,
    },
    Remove {
        account: String,
        everywhere: bool,
    },
    Alias {
        account: String,
        name: Option<String>,
    },
    /// Grok and Copilot: show or set auto-switch.
    Auto {
        on: Option<bool>,
        threshold: Option<f64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum OnOff {
    On,
    Off,
}

#[derive(Parser, Debug)]
#[command(name = "swap", help_template = help::HELP_TEMPLATE)]
struct SwapArgs {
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
    /// List the accounts, with their usage
    #[command(visible_alias = "ls")]
    List,
    /// Sign in to another account with the tool's own sign-in (the current one is parked and put
    /// back if you cancel)
    Add {
        /// A name to use instead of the account number
        #[arg(long)]
        alias: Option<String>,
        /// Quit the app if it is open, and reopen it after
        #[arg(long)]
        reopen: bool,
    },
    /// Save an API key as an account (Grok only). The key is asked for, or read from stdin
    AddKey {
        /// - to read the key from stdin (the key itself is never taken here)
        #[arg(value_name = "-", hide_possible_values = true)]
        dash: Option<String>,
        /// Read the key from stdin
        #[arg(long)]
        stdin: bool,
        #[arg(long)]
        alias: Option<String>,
    },
    /// Make an account the one the tool uses
    Switch {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        /// Quit the app if it is open, and reopen it on the new account
        #[arg(long)]
        reopen: bool,
    },
    /// Sign an account that was signed out in again
    Login {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        #[arg(long)]
        reopen: bool,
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
    /// Name an account, or clear its name with --unset
    Alias {
        #[arg(value_name = "NUM|ALIAS")]
        account: String,
        name: Option<String>,
        #[arg(long, conflicts_with = "name")]
        unset: bool,
    },
    /// Show or set auto-switch: move to the account with the most left when one runs low (Grok,
    /// Copilot and Kiro)
    Auto {
        #[arg(value_enum)]
        state: Option<OnOff>,
        /// Switch when the active account's tightest window reaches this percent (50-100)
        #[arg(long)]
        threshold: Option<f64>,
    },
}

const SUPPORTED: &str = "list, add, switch, login, remove, alias";

/// The verbs only some swap providers have.
fn has_verb(provider: Provider, verb: &str) -> bool {
    match verb {
        "add-key" => provider == Provider::Grok,
        "auto" => matches!(
            provider,
            Provider::Grok | Provider::Copilot | Provider::Kiro
        ),
        _ => true,
    }
}

fn command(provider: Provider) -> clap::Command {
    let id = provider.name();
    let label = provider.label();
    let examples = format!(
        "Examples:\n  {{ai}} --provider {id} add --alias home\n  \
         {{ai}} --provider {id} switch home\n  {{ai}} --provider {id} list --json"
    );
    SwapArgs::command()
        .name(id)
        .bin_name(format!("haryx ai --provider {id}"))
        .about(format!(
            "{label} accounts. A switch changes the sign-in {label} uses on this machine."
        ))
        .after_help(p(&examples))
}

fn unsupported(provider: Provider, verb: &str) -> Error {
    let extra = match provider {
        Provider::Grok => ", auto, add-key",
        Provider::Copilot | Provider::Kiro => ", auto",
        _ => "",
    };
    command(provider).error(
        ErrorKind::InvalidSubcommand,
        format!(
            "'{verb}' is not available for {}. {} accounts support: {SUPPORTED}{extra}",
            provider.label(),
            provider.label()
        ),
    )
}

pub(super) fn parse(provider: Provider, rest: &[String]) -> Result<Invocation, Error> {
    if let Some(first) = rest.first()
        && !first.starts_with('-')
        && (command(provider).find_subcommand(first).is_none() || !has_verb(provider, first))
    {
        return Err(unsupported(provider, first));
    }
    let matches = command(provider).try_get_matches_from(
        std::iter::once(provider.name().to_owned()).chain(rest.iter().cloned()),
    )?;
    let args = SwapArgs::from_arg_matches(&matches)?;
    let action = match args.action {
        Action::List => SwapAction::List,
        Action::Add { alias, reopen } => SwapAction::Add { alias, reopen },
        Action::AddKey { dash, stdin, alias } => {
            // Checked here, not by clap: clap's own error would repeat the value, a key.
            if dash.as_deref().is_some_and(|d| d != "-") {
                return Err(command(provider).error(
                    ErrorKind::InvalidValue,
                    "add-key does not take the key on the command line, where shell history \
                     keeps it: pipe it with `add-key --stdin` (or `-`), or leave it out to be \
                     asked",
                ));
            }
            SwapAction::AddKey {
                stdin: stdin || dash.is_some(),
                alias,
            }
        }
        Action::Switch { account, reopen } => SwapAction::Switch { account, reopen },
        Action::Login { account, reopen } => SwapAction::Login { account, reopen },
        Action::Remove {
            account,
            everywhere,
        } => SwapAction::Remove {
            account,
            everywhere,
        },
        Action::Alias {
            account,
            name,
            unset,
        } => {
            if name.is_none() && !unset {
                return Err(command(provider).error(
                    ErrorKind::MissingRequiredArgument,
                    "give a NAME, or --unset to clear it",
                ));
            }
            SwapAction::Alias { account, name }
        }
        Action::Auto { state, threshold } => SwapAction::Auto {
            on: state.map(|s| s == OnOff::On),
            threshold,
        },
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::SwapProvider {
            provider,
            action,
            json: args.json,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(provider: Provider, argv: &[&str]) -> Result<(SwapAction, bool), Error> {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        match parse(provider, &args)?.command {
            Command::SwapProvider {
                provider: p,
                action,
                json,
            } => {
                assert_eq!(p, provider);
                Ok((action, json))
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn definition_is_consistent() {
        SwapArgs::command().debug_assert();
        command(Provider::Zed).debug_assert();
    }

    #[test]
    fn parses_each_action() {
        let g = Provider::Grok;
        assert_eq!(
            parsed(g, &["ls", "--json"]).unwrap(),
            (SwapAction::List, true)
        );
        assert_eq!(
            parsed(g, &["add", "--alias", "home", "--reopen"])
                .unwrap()
                .0,
            SwapAction::Add {
                alias: Some("home".into()),
                reopen: true
            }
        );
        assert_eq!(
            parsed(g, &["add-key", "-", "--alias", "api"]).unwrap().0,
            SwapAction::AddKey {
                stdin: true,
                alias: Some("api".into())
            }
        );
        assert_eq!(
            parsed(g, &["add-key", "--stdin"]).unwrap().0,
            SwapAction::AddKey {
                stdin: true,
                alias: None
            }
        );
        assert_eq!(
            parsed(g, &["add-key"]).unwrap().0,
            SwapAction::AddKey {
                stdin: false,
                alias: None
            }
        );
        assert_eq!(
            parsed(Provider::Zed, &["switch", "work", "--reopen", "--json"]).unwrap(),
            (
                SwapAction::Switch {
                    account: "work".into(),
                    reopen: true
                },
                true
            )
        );
    }

    #[test]
    fn parses_the_slot_actions() {
        let g = Provider::Grok;
        assert_eq!(
            parsed(Provider::Copilot, &["login", "2"]).unwrap().0,
            SwapAction::Login {
                account: "2".into(),
                reopen: false
            }
        );
        assert_eq!(
            parsed(g, &["rm", "2"]).unwrap().0,
            SwapAction::Remove {
                account: "2".into(),
                everywhere: false
            }
        );
        assert_eq!(
            parsed(g, &["remove", "2", "--everywhere"]).unwrap().0,
            SwapAction::Remove {
                account: "2".into(),
                everywhere: true
            }
        );
        assert_eq!(
            parsed(g, &["alias", "1", "--unset"]).unwrap().0,
            SwapAction::Alias {
                account: "1".into(),
                name: None
            }
        );
        assert!(parsed(g, &["alias", "1"]).is_err());
        assert!(parsed(g, &["switch"]).is_err());
    }

    #[test]
    fn add_key_never_takes_the_key_on_the_command_line() {
        let key = "xai-0123456789abcdef";
        let err = parsed(Provider::Grok, &["add-key", key])
            .unwrap_err()
            .to_string();
        assert!(err.contains("stdin"), "{err}");
        assert!(!err.contains(key), "{err}");
    }

    #[test]
    fn add_key_is_grok_only_and_other_verbs_say_what_applies() {
        let err = parsed(Provider::Zed, &["add-key"]).unwrap_err().to_string();
        assert!(err.contains("not available for Zed"), "{err}");
        let err = parsed(Provider::Copilot, &["run"]).unwrap_err().to_string();
        assert!(err.contains("not available for GitHub Copilot"), "{err}");
        assert!(!err.contains("add-key"), "{err}");
        let err = parsed(Provider::Grok, &["wake"]).unwrap_err().to_string();
        assert!(err.contains("add-key"), "{err}");
    }

    #[test]
    fn auto_is_for_grok_and_copilot_only() {
        assert_eq!(
            parsed(
                Provider::Grok,
                &["auto", "on", "--threshold", "80", "--json"]
            )
            .unwrap(),
            (
                SwapAction::Auto {
                    on: Some(true),
                    threshold: Some(80.0)
                },
                true
            )
        );
        assert_eq!(
            parsed(Provider::Copilot, &["auto"]).unwrap().0,
            SwapAction::Auto {
                on: None,
                threshold: None
            }
        );
        let err = parsed(Provider::Zed, &["auto", "on"])
            .unwrap_err()
            .to_string();
        assert!(err.contains("not available for Zed"), "{err}");
        let err = parsed(Provider::Copilot, &["run"]).unwrap_err().to_string();
        assert!(err.contains("auto"), "{err}");
    }
}
