//! `haryx team …`: share token accounts with the members of a team.
//! Plan and contract: `docs/team-share-plan.md`.

use clap::{Parser, Subcommand};

use super::help::{HELP_TEMPLATE, p};
use super::{Command, Error, Invocation};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamVerb {
    List,
    Show,
    Create {
        name: String,
        label: String,
    },
    Invite {
        email: Option<String>,
        days: Option<u32>,
        uses: Option<u32>,
    },
    Revoke {
        invite: String,
    },
    Join {
        code: String,
        label: String,
    },
    Approve {
        member: String,
    },
    Remove {
        member: String,
    },
    Role {
        member: String,
        role: String,
    },
    Leave,
    Rename {
        name: String,
    },
    Delete {
        yes: bool,
    },
    Share {
        account: String,
        to: Vec<String>,
    },
    Unshare {
        account: String,
        from: Option<String>,
    },
    Rotate {
        account: String,
    },
}

/// One `team` invocation: the verb, the `--team` it names, and `--json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamAction {
    pub verb: TeamVerb,
    pub team: Option<String>,
    pub json: bool,
}

#[derive(Parser, Debug)]
#[command(
    name = "team",
    bin_name = format!("{} team", haryx_core::PROG),
    about = p("Share setup-token and API-key accounts with the members of a team, end-to-end \
               encrypted to each member's sync key. Browser logins are never shared."),
    after_help = team_epilog(),
    help_template = HELP_TEMPLATE,
    disable_help_subcommand = true,
    subcommand_value_name = "{list,show,create,invite,revoke,join,approve,remove,role,leave,rename,delete,share,unshare,rotate}",
    subcommand_help_heading = "Actions",
)]
struct TeamArgs {
    /// Print the result as JSON
    #[arg(long, global = true)]
    json: bool,
    /// Enable debug logging
    #[arg(long, global = true)]
    debug: bool,
    /// The team (its id or exact name); may be left out when you are in exactly one team
    #[arg(long, global = true, value_name = "TEAM")]
    team: Option<String>,
    #[command(subcommand)]
    action: Option<Verb>,
}

#[derive(Subcommand, Debug)]
enum Verb {
    /// Your teams, your open invites and your fingerprint (the default)
    List,
    /// A team's members, open invites and shared accounts
    Show,
    /// Create a team; you become its admin
    Create {
        #[arg(value_name = "NAME")]
        name: String,
        /// The name the other members see for you
        #[arg(long, value_name = "LABEL")]
        label: String,
    },
    /// Invite by email, or make a code link (no --email)
    Invite {
        #[arg(long, value_name = "EMAIL")]
        email: Option<String>,
        /// Days the invite stays valid (default 7)
        #[arg(long, value_name = "N")]
        days: Option<u32>,
        /// How many people a code link admits (default 10)
        #[arg(long, value_name = "N")]
        uses: Option<u32>,
    },
    /// Revoke an open invite
    Revoke {
        #[arg(value_name = "INVITE_ID")]
        invite: String,
    },
    /// Join with a code, an invite link, or an email invite's id
    Join {
        #[arg(value_name = "CODE|LINK|INVITE_ID")]
        code: String,
        /// The name the team's admins see for you
        #[arg(long, value_name = "LABEL")]
        label: String,
    },
    /// Approve a pending member (compare their fingerprint first)
    Approve {
        #[arg(value_name = "MEMBER")]
        member: String,
    },
    /// Remove a member; their shared accounts leave their machines on the next sync
    Remove {
        #[arg(value_name = "MEMBER")]
        member: String,
    },
    /// Make a member an admin, or an admin a member
    Role {
        #[arg(value_name = "MEMBER")]
        member: String,
        #[arg(value_name = "ROLE", value_parser = ["admin", "member"])]
        role: String,
    },
    /// Leave the team
    Leave,
    /// Rename the team
    Rename {
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Delete the team and everything shared in it
    Delete {
        /// Do not ask for confirmation
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Share a token account with members (no --to: with everyone, now and later)
    Share {
        #[arg(value_name = "ACCOUNT")]
        account: String,
        #[arg(long, value_name = "MEMBER", num_args = 1..)]
        to: Vec<String>,
        /// No longer needed: sharing never asks for confirmation. Still accepted, and ignored, so
        /// older scripts and apps keep working.
        #[arg(long, hide = true)]
        accept_risk: bool,
    },
    /// Stop sharing an account (with everyone, or one member)
    Unshare {
        #[arg(value_name = "ACCOUNT")]
        account: String,
        #[arg(long, value_name = "MEMBER")]
        from: Option<String>,
    },
    /// Send an account's current token to everyone it is shared with
    Rotate {
        #[arg(value_name = "ACCOUNT")]
        account: String,
    },
}

fn team_epilog() -> String {
    p("Teams need sync set up ('{prog} sync unlock'): shares are encrypted to each member's sync \
key, and arrive on their machines with '{prog} sync'. MEMBER is a user id, a unique prefix of one, \
or a label; ACCOUNT is a slot number, alias or email.

Examples:
  {prog} team create Studio --label Hai
  {prog} team invite --email an@example.com
  {prog} team approve An
  {prog} team share work@example.com --to An")
}

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    let args =
        TeamArgs::try_parse_from(std::iter::once("team".to_owned()).chain(rest.iter().cloned()))?;
    let verb = match args.action {
        None | Some(Verb::List) => TeamVerb::List,
        Some(Verb::Show) => TeamVerb::Show,
        Some(Verb::Create { name, label }) => TeamVerb::Create { name, label },
        Some(Verb::Invite { email, days, uses }) => TeamVerb::Invite { email, days, uses },
        Some(Verb::Revoke { invite }) => TeamVerb::Revoke { invite },
        Some(Verb::Join { code, label }) => TeamVerb::Join { code, label },
        Some(Verb::Approve { member }) => TeamVerb::Approve { member },
        Some(Verb::Remove { member }) => TeamVerb::Remove { member },
        Some(Verb::Role { member, role }) => TeamVerb::Role { member, role },
        Some(Verb::Leave) => TeamVerb::Leave,
        Some(Verb::Rename { name }) => TeamVerb::Rename { name },
        Some(Verb::Delete { yes }) => TeamVerb::Delete { yes },
        Some(Verb::Share {
            account,
            to,
            accept_risk: _,
        }) => TeamVerb::Share { account, to },
        Some(Verb::Unshare { account, from }) => TeamVerb::Unshare { account, from },
        Some(Verb::Rotate { account }) => TeamVerb::Rotate { account },
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::Team(TeamAction {
            verb,
            team: args.team,
            json: args.json,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn action(argv: &[&str]) -> TeamAction {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        match parse(&args).unwrap().command {
            Command::Team(action) => action,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn definition_is_consistent() {
        TeamArgs::command().debug_assert();
    }

    #[test]
    fn bare_team_lists_and_flags_work_anywhere() {
        assert_eq!(action(&[]).verb, TeamVerb::List);
        let a = action(&["show", "--team", "Studio", "--json"]);
        assert_eq!(
            (a.verb, a.team.as_deref(), a.json),
            (TeamVerb::Show, Some("Studio"), true)
        );
    }

    #[test]
    fn accept_risk_is_still_accepted_but_hidden_and_ignored() {
        assert_eq!(
            action(&["share", "work@example.com", "--accept-risk"]).verb,
            TeamVerb::Share {
                account: "work@example.com".into(),
                to: vec![],
            }
        );
        let mut cmd = TeamArgs::command();
        let help = cmd
            .find_subcommand_mut("share")
            .expect("share verb")
            .render_long_help()
            .to_string();
        assert!(!help.contains("accept-risk"), "{help}");
    }

    #[test]
    fn verbs_parse() {
        assert_eq!(
            action(&["share", "work@example.com", "--to", "An", "Minh"]).verb,
            TeamVerb::Share {
                account: "work@example.com".into(),
                to: vec!["An".into(), "Minh".into()],
            }
        );
        assert_eq!(
            action(&["unshare", "3", "--from", "An"]).verb,
            TeamVerb::Unshare {
                account: "3".into(),
                from: Some("An".into())
            }
        );
        assert_eq!(
            action(&["revoke", "5e6f7a8b"]).verb,
            TeamVerb::Revoke {
                invite: "5e6f7a8b".into()
            }
        );
        assert_eq!(
            action(&["role", "An", "admin"]).verb,
            TeamVerb::Role {
                member: "An".into(),
                role: "admin".into()
            }
        );
        assert!(parse(&["role".into(), "An".into(), "owner".into()]).is_err());
        assert!(
            parse(&["create".into(), "Studio".into()]).is_err(),
            "--label is needed"
        );
    }
}
