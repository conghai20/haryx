//! `haryx ai ci`: keep GitHub Actions secrets and GitLab CI/CD variables on a token account with quota left (plan:
//! `docs/ci-secrets-plan.md`).

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};

use super::help::{self, p, sub_bin};
use super::{Command, Error, Invocation};

/// `ci` verbs.
#[derive(Debug, Clone, PartialEq)]
pub enum CiAction {
    Status {
        json: bool,
    },
    Add {
        repo: String,
        gitlab: bool,
        environment: Option<String>,
        secret: Option<String>,
        account: Option<String>,
        group: Option<String>,
        no_push: bool,
        json: bool,
    },
    Remove {
        target: String,
        delete_secret: bool,
        json: bool,
    },
    Sync {
        target: Option<String>,
        force: bool,
        dry_run: bool,
        json: bool,
    },
}

#[derive(Parser, Debug)]
#[command(
    name = "ci",
    bin_name = sub_bin("ci"),
    about = p("Keep a GitHub Actions secret or GitLab CI/CD variable (CLAUDE_CODE_OAUTH_TOKEN or \
               ANTHROPIC_API_KEY) on a token account, and move it to the account with the most \
               quota left."),
    after_help = ci_epilog(),
    help_template = help::HELP_TEMPLATE,
    disable_help_subcommand = true,
    subcommand_value_name = "{status,add,remove,sync}",
    subcommand_help_heading = "Actions",
)]
struct CiArgs {
    /// Enable debug logging
    #[arg(long, global = true)]
    debug: bool,

    #[command(subcommand)]
    action: Option<Verb>,
}

#[derive(Subcommand, Debug)]
enum Verb {
    /// List the secrets HaryX keeps and what each holds (the default)
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Keep a secret on OWNER/REPO filled, then push it now
    Add {
        /// The repository: OWNER/REPO or its GitHub URL (GitLab: GROUP/PROJECT or its URL)
        #[arg(value_name = "OWNER/REPO")]
        repo: String,
        /// A GitLab CI/CD variable instead of a GitHub secret (implied by a gitlab.com URL)
        #[arg(long)]
        gitlab: bool,
        /// A deployment environment's secret (GitLab: an environment scope such as review/*)
        #[arg(long = "env", value_name = "NAME")]
        environment: Option<String>,
        /// The secret's name (default CLAUDE_CODE_OAUTH_TOKEN, or ANTHROPIC_API_KEY for an API key)
        #[arg(long, value_name = "NAME")]
        secret: Option<String>,
        /// Pin one account instead of following the one with most quota left
        #[arg(long, value_name = "NUM|EMAIL|ALIAS", conflicts_with = "group")]
        account: Option<String>,
        /// Follow the account with most quota left inside this group only
        #[arg(long, value_name = "NAME")]
        group: Option<String>,
        /// Save the target without pushing (the next sync pushes it)
        #[arg(long)]
        no_push: bool,
        #[arg(long)]
        json: bool,
    },
    /// Stop keeping a secret (TARGET as 'status' shows it)
    #[command(visible_alias = "rm")]
    Remove {
        #[arg(value_name = "TARGET")]
        target: String,
        /// Also delete the secret on GitHub or GitLab
        #[arg(long)]
        delete_secret: bool,
        #[arg(long)]
        json: bool,
    },
    /// Push every secret whose account or token changed
    Sync {
        /// Only this target
        #[arg(value_name = "TARGET")]
        target: Option<String>,
        /// Push even when nothing changed
        #[arg(long)]
        force: bool,
        /// Decide and print, push nothing
        #[arg(long, conflicts_with = "force")]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

fn ci_epilog() -> String {
    p("The push runs 'gh secret set' (GitLab: 'glab variable update', or 'set' the first time, as a
masked variable) with the token on stdin, signed in as that CLI is: HaryX never asks for a GitHub
or GitLab token. A sync with nothing changed reads local files only, so it is safe to
run often; the HaryX app runs it on its own refresh.

Examples:
  {ai} ci add me/app                       follow the setup-token with most quota left
  {ai} ci add me/app --account 2           pin account 2
  {ai} ci add me/app --env prod --group ci only accounts in group 'ci'
  {ai} ci add --gitlab acme/backend/api    a GitLab CI/CD variable
  {ai} ci sync                             push what changed
  {ai} ci remove me/app:CLAUDE_CODE_OAUTH_TOKEN --delete-secret
  {ai} ci status --json")
}

fn usage_error(message: &str) -> Error {
    CiArgs::command().error(ErrorKind::ArgumentConflict, message)
}

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    let args = CiArgs::try_parse_from(
        std::iter::once(haryx_core::PROG.to_owned()).chain(rest.iter().cloned()),
    )?;
    let action = match args.action.unwrap_or(Verb::Status { json: false }) {
        Verb::Status { json } => CiAction::Status { json },
        Verb::Add {
            repo,
            gitlab,
            environment,
            secret,
            account,
            group,
            no_push,
            json,
        } => {
            if group.as_deref().is_some_and(|g| g.trim().is_empty()) {
                return Err(usage_error("--group needs a name"));
            }
            CiAction::Add {
                repo,
                gitlab,
                environment,
                secret,
                account,
                group,
                no_push,
                json,
            }
        }
        Verb::Remove {
            target,
            delete_secret,
            json,
        } => CiAction::Remove {
            target,
            delete_secret,
            json,
        },
        Verb::Sync {
            target,
            force,
            dry_run,
            json,
        } => CiAction::Sync {
            target,
            force,
            dry_run,
            json,
        },
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::Ci(action),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(argv: &[&str]) -> Result<CiAction, Error> {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        parse(&args).map(|inv| match inv.command {
            Command::Ci(action) => action,
            other => panic!("unexpected {other:?}"),
        })
    }

    #[test]
    fn definition_is_consistent() {
        CiArgs::command().debug_assert();
    }

    #[test]
    fn bare_ci_is_status() {
        assert_eq!(parse_args(&[]).unwrap(), CiAction::Status { json: false });
    }

    #[test]
    fn add_takes_its_options() {
        let action = parse_args(&[
            "add",
            "me/app",
            "--env",
            "prod",
            "--group",
            "ci",
            "--no-push",
            "--json",
        ])
        .unwrap();
        assert_eq!(
            action,
            CiAction::Add {
                repo: "me/app".into(),
                gitlab: false,
                environment: Some("prod".into()),
                secret: None,
                account: None,
                group: Some("ci".into()),
                no_push: true,
                json: true,
            }
        );
    }

    #[test]
    fn account_and_group_conflict() {
        assert!(parse_args(&["add", "me/app", "--account", "1", "--group", "ci"]).is_err());
    }

    #[test]
    fn force_and_dry_run_conflict() {
        assert!(parse_args(&["sync", "--force", "--dry-run"]).is_err());
    }

    #[test]
    fn rm_is_remove() {
        assert_eq!(
            parse_args(&["rm", "me/app:X"]).unwrap(),
            CiAction::Remove {
                target: "me/app:X".into(),
                delete_secret: false,
                json: false,
            }
        );
    }
}
