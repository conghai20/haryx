//! `haryx ai accounts`: every provider's accounts in one list (see `haryx_core::provider::feed`).

use clap::Parser;
use haryx_core::provider::Provider;

use super::help::{self, p, sub_bin};
use super::{Command, Error, Invocation};

#[derive(Parser, Debug)]
#[command(
    name = "accounts",
    bin_name = sub_bin("accounts"),
    about = p("Every AI tool's accounts (Claude, Gemini, Antigravity, Codex) in one list, with their \
               usage windows. What the apps' dashboard reads."),
    after_help = p("Examples:\n  {ai} accounts\n  {ai} accounts --json\n  \
                    {ai} accounts --only claude,codex --json"),
    help_template = help::HELP_TEMPLATE,
)]
struct AccountsArgs {
    /// Enable debug logging
    #[arg(long)]
    debug: bool,
    /// Print JSON (contract: accounts-all.json)
    #[arg(long)]
    json: bool,
    /// Only these tools, comma-separated (claude, gemini, antigravity, codex, grok, copilot, zed, kiro)
    #[arg(long, value_delimiter = ',', value_parser = provider)]
    only: Vec<Provider>,
}

fn provider(name: &str) -> Result<Provider, String> {
    Provider::parse(name).ok_or_else(|| {
        format!(
            "'{name}' is not one of claude, gemini, antigravity, codex, grok, copilot, zed, kiro"
        )
    })
}

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    let args = AccountsArgs::try_parse_from(
        std::iter::once(haryx_core::PROG.to_owned()).chain(rest.iter().cloned()),
    )?;
    Ok(Invocation {
        debug: args.debug,
        command: Command::Accounts {
            only: args.only,
            json: args.json,
        },
    })
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn parse_args(argv: &[&str]) -> Command {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        parse(&args).unwrap().command
    }

    #[test]
    fn definition_is_consistent() {
        AccountsArgs::command().debug_assert();
    }

    #[test]
    fn takes_json_and_a_provider_list() {
        assert_eq!(
            parse_args(&[]),
            Command::Accounts {
                only: vec![],
                json: false
            }
        );
        assert_eq!(
            parse_args(&["--json", "--only", "codex,claude"]),
            Command::Accounts {
                only: vec![Provider::Codex, Provider::Claude],
                json: true
            }
        );
        let args: Vec<String> = ["--only", "nope"].iter().map(|s| (*s).to_owned()).collect();
        assert!(parse(&args).is_err());
    }
}
