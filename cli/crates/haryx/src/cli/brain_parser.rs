//! `haryx brain …`: the second brain, an Obsidian vault synced through a private GitHub repository.
//! Plan and contract: `docs/second-brain-plan.md`, `packages/contracts/haryx/brain-status.json`.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use super::help::{HELP_TEMPLATE, p};
use super::{Command, Error, Invocation};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
}

/// Which GitHub sign-in git uses on this machine (`haryx brain auth --use`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AuthChoice {
    /// The first way that works: WeCoAp link, then gh, then the kept token
    Auto,
    /// The GitHub account linked to your WeCoAp sign-in
    Wecoap,
    /// The gh CLI's GitHub login
    Gh,
    /// The token kept by HaryX
    Token,
}

/// A connection: the service mirrored into a vault folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionName {
    Notion,
}

/// What to do with a connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionVerb {
    /// Token on stdin (`--token -`) or already kept; `root`: Notion's root page link.
    Connect {
        token_stdin: bool,
        root: Option<String>,
    },
    Disconnect,
    RunHere,
    Status,
}

impl Switch {
    pub fn is_on(self) -> bool {
        self == Switch::On
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrainVerb {
    Init {
        path: PathBuf,
        repo: Option<String>,
    },
    Sync {
        scheduled: bool,
    },
    Move {
        path: PathBuf,
    },
    Disconnect,
    Open,
    Status,
    Schedule(Switch),
    Pause,
    Resume,
    Auth {
        token_stdin: bool,
        wecoap: bool,
        clear: bool,
        use_way: Option<AuthChoice>,
        list: bool,
    },
    Repos,
    Connection(ConnectionName, ConnectionVerb),
    Agents(Switch),
    Workflow(WorkflowVerb),
    Doctor,
    GitCredential {
        operation: String,
    },
}

/// `haryx brain workflow …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkflowVerb {
    List,
    Add {
        preset: String,
    },
    Apply {
        name: String,
        sha: Option<String>,
        yes: bool,
    },
    Remove {
        name: String,
        delete: bool,
    },
    Diff {
        name: String,
    },
    Generate {
        provider: String,
        name: String,
        description: String,
        replace: bool,
    },
    Run {
        name: String,
        provider: Option<String>,
    },
    Schedule {
        name: String,
        /// `None`: turn the schedule off.
        set: Option<ScheduleArgs>,
    },
}

/// `haryx brain workflow schedule <name> --provider … --repeat …`, as typed; checked in core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleArgs {
    pub provider: String,
    pub repeat: String,
    pub at: Option<String>,
    pub day: Option<String>,
    pub hours: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrainAction {
    pub verb: BrainVerb,
    pub json: bool,
}

#[derive(Parser, Debug)]
#[command(
    name = "brain",
    bin_name = format!("{} brain", haryx_core::PROG),
    about = p("Your second brain: an Obsidian vault in a private GitHub repository, synced both \
               ways on every machine that runs HaryX."),
    after_help = brain_epilog(),
    help_template = HELP_TEMPLATE,
    disable_help_subcommand = true,
    subcommand_value_name = "{status,init,sync,open,move,disconnect,schedule,pause,resume,auth,repos,notion,agents,workflow,doctor}",
    subcommand_help_heading = "Actions",
)]
struct BrainArgs {
    /// Print the result as JSON
    #[arg(long, global = true)]
    json: bool,
    /// Enable debug logging
    #[arg(long, global = true)]
    debug: bool,
    #[command(subcommand)]
    action: Option<Verb>,
}

#[derive(Subcommand, Debug)]
enum Verb {
    /// Where the vault is, its sync state and what needs you (the default)
    Status,
    /// Set the vault up in the folder you choose: turn it into the repository, or clone into it
    Init {
        /// The vault folder. Required: HaryX never picks one for you
        #[arg(value_name = "PATH")]
        path: PathBuf,
        /// owner/name or an https:// URL (default: the repository your other machines use)
        #[arg(long, value_name = "REPO")]
        repo: Option<String>,
    },
    /// Sync now: commit here, merge from GitHub, push
    Sync {
        /// Run by the background task: quiet unless something needs the user
        #[arg(long, hide = true)]
        scheduled: bool,
    },
    /// Open the vault in Obsidian
    Open,
    /// Use another folder for the vault: an empty one (cloned into) or a copy of it
    Move {
        #[arg(value_name = "PATH")]
        path: PathBuf,
    },
    /// Stop using the vault on this machine: background sync off, agents unlinked; files kept
    Disconnect,
    /// Turn the background sync (every 2 minutes) on or off
    Schedule {
        #[arg(value_enum)]
        state: Switch,
    },
    /// Stop syncing without removing anything
    Pause,
    /// Start syncing again
    Resume,
    /// Show how git signs in to GitHub, or set a way in
    Auth {
        /// Read a fine-grained GitHub token from stdin ('-') and keep it
        #[arg(long, value_name = "-", value_parser = ["-"])]
        token: Option<String>,
        /// Link GitHub to your WeCoAp sign-in, in the browser
        #[arg(long, conflicts_with = "token")]
        wecoap: bool,
        /// Forget the kept token on this machine
        #[arg(long, conflicts_with_all = ["token", "wecoap"])]
        clear: bool,
        /// Use only this GitHub sign-in here ('auto': the first that works)
        #[arg(long = "use", value_enum, value_name = "WAY", conflicts_with_all = ["token", "wecoap", "clear"])]
        use_way: Option<AuthChoice>,
        /// List the GitHub sign-ins this machine has, with their accounts
        #[arg(long, conflicts_with_all = ["token", "wecoap", "clear", "use_way"])]
        list: bool,
    },
    /// List the private repositories the GitHub sign-in can reach
    Repos,
    /// Keep the vault and a Notion page (with everything under it) in step, both ways
    Notion {
        #[command(subcommand)]
        action: Option<NotionVerb>,
    },
    /// Tell your installed AI agents about the vault (a second-brain skill), or stop
    Agents {
        #[arg(value_enum)]
        state: Switch,
    },
    /// Workflows your AI agents follow in the vault (_workflows/): add, generate with AI, apply
    Workflow {
        #[command(subcommand)]
        action: Option<WorkflowCmd>,
    },
    /// Check git, git-lfs, the GitHub sign-in, the remote and Obsidian
    Doctor,
    /// The git credential helper (git runs this; not for people)
    #[command(hide = true)]
    GitCredential {
        #[arg(value_name = "OPERATION")]
        operation: String,
    },
}

#[derive(Subcommand, Debug)]
enum NotionVerb {
    /// Connect a Notion page: an internal integration token (stdin) and the page's link
    Connect {
        /// Read the integration token from stdin ('-'); kept like other HaryX secrets
        #[arg(long, value_name = "-", value_parser = ["-"])]
        token: Option<String>,
        /// The root page's link (shared with the integration: ••• → Connections)
        #[arg(long, value_name = "LINK")]
        root: Option<String>,
    },
    /// Stop syncing Notion; the notes and the pages stay
    Disconnect,
    /// Sync Notion from this machine from now on
    RunHere,
    /// The connection's state (the default)
    Status,
}

#[derive(Subcommand, Debug)]
enum WorkflowCmd {
    /// The workflows in the vault and their state on this machine, and the presets (the default)
    List,
    /// Write a preset into the vault's _workflows/ folder (not applied)
    Add {
        #[arg(value_name = "PRESET")]
        preset: String,
    },
    /// Give a workflow to this machine's AI agents, after showing what they will follow
    Apply {
        #[arg(value_name = "NAME")]
        name: String,
        /// Refuse unless the workflow's text still has this hash (the one you were shown)
        #[arg(long, value_name = "SHA256")]
        sha: Option<String>,
        /// Do not ask
        #[arg(long)]
        yes: bool,
    },
    /// Take a workflow away from this machine's AI agents; the vault keeps it
    Remove {
        #[arg(value_name = "NAME")]
        name: String,
        /// Also delete it from the vault (and so from every machine)
        #[arg(long)]
        delete: bool,
    },
    /// What changed in a workflow since it was applied on this machine
    Diff {
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Draft a workflow from a description with an AI agent you have (read-only); not applied
    Generate {
        /// claude or codex ('list' shows which are ready here)
        #[arg(long, value_name = "PROVIDER")]
        provider: String,
        /// The workflow's name: lowercase letters, digits and dashes
        #[arg(long, value_name = "NAME")]
        name: String,
        /// Replace a workflow of that name in the vault
        #[arg(long)]
        replace: bool,
        /// What the workflow should do, in your words
        #[arg(value_name = "DESCRIPTION")]
        description: String,
    },
    /// Run an applied workflow now, read-only; its answer is saved as a note in inbox/
    Run {
        #[arg(value_name = "NAME")]
        name: String,
        /// claude or codex (default: the one its schedule uses)
        #[arg(long, value_name = "PROVIDER")]
        provider: Option<String>,
    },
    /// Run an applied workflow by itself on this machine, during the background sync
    #[command(group(clap::ArgGroup::new("when").required(true).args(["repeat", "off"])))]
    Schedule {
        #[arg(value_name = "NAME")]
        name: String,
        /// daily, weekly or hours
        #[arg(long, value_name = "REPEAT", value_parser = ["daily", "weekly", "hours"], requires = "provider")]
        repeat: Option<String>,
        /// claude or codex
        #[arg(long, value_name = "PROVIDER")]
        provider: Option<String>,
        /// The time on this machine's clock, HH:MM (daily, weekly)
        #[arg(long, value_name = "HH:MM")]
        at: Option<String>,
        /// mon, tue, wed, thu, fri, sat or sun (weekly)
        #[arg(long, value_name = "DAY")]
        day: Option<String>,
        /// Every this many hours, 1 to 24 (hours)
        #[arg(long, value_name = "N")]
        hours: Option<u32>,
        /// Stop running it by itself
        #[arg(long, conflicts_with_all = ["repeat", "provider", "at", "day", "hours"])]
        off: bool,
    },
}

fn workflow_verb(v: Option<WorkflowCmd>) -> WorkflowVerb {
    match v {
        None | Some(WorkflowCmd::List) => WorkflowVerb::List,
        Some(WorkflowCmd::Add { preset }) => WorkflowVerb::Add { preset },
        Some(WorkflowCmd::Apply { name, sha, yes }) => WorkflowVerb::Apply { name, sha, yes },
        Some(WorkflowCmd::Remove { name, delete }) => WorkflowVerb::Remove { name, delete },
        Some(WorkflowCmd::Diff { name }) => WorkflowVerb::Diff { name },
        Some(WorkflowCmd::Run { name, provider }) => WorkflowVerb::Run { name, provider },
        Some(WorkflowCmd::Schedule {
            name,
            repeat,
            provider,
            at,
            day,
            hours,
            off: _,
        }) => WorkflowVerb::Schedule {
            name,
            set: repeat.zip(provider).map(|(repeat, provider)| ScheduleArgs {
                provider,
                repeat,
                at,
                day,
                hours,
            }),
        },
        Some(WorkflowCmd::Generate {
            provider,
            name,
            replace,
            description,
        }) => WorkflowVerb::Generate {
            provider,
            name,
            description,
            replace,
        },
    }
}

fn notion_verb(v: Option<NotionVerb>) -> ConnectionVerb {
    match v {
        None | Some(NotionVerb::Status) => ConnectionVerb::Status,
        Some(NotionVerb::Connect { token, root }) => ConnectionVerb::Connect {
            token_stdin: token.is_some(),
            root,
        },
        Some(NotionVerb::Disconnect) => ConnectionVerb::Disconnect,
        Some(NotionVerb::RunHere) => ConnectionVerb::RunHere,
    }
}

fn brain_epilog() -> String {
    p("Notes, attachments (in Git LFS) and Obsidian settings sync; a note changed on two machines \
at once gets Git's conflict markers on the second, and that machine holds its pushes until they \
are gone.

Examples:
  {prog} brain init \"~/Documents/Personal Vault\" --repo you/second-brain
  {prog} brain status
  {prog} brain open
  {prog} brain auth --list
  {prog} brain auth --use gh
  {prog} brain repos
  {prog} brain workflow add reading-synthesis
  {prog} brain workflow apply reading-synthesis
  {prog} brain workflow generate --provider claude --name podcast-actions \"For each podcast I paste, list three actions\"
  echo \"$NOTION_TOKEN\" | {prog} brain notion connect --token - --root https://www.notion.so/Brain-1429989fe8ac4effbc8f57f56486db54
  echo \"$TOKEN\" | {prog} brain auth --token -")
}

pub(super) fn parse(rest: &[String]) -> Result<Invocation, Error> {
    let args =
        BrainArgs::try_parse_from(std::iter::once("brain".to_owned()).chain(rest.iter().cloned()))?;
    let verb = match args.action {
        None | Some(Verb::Status) => BrainVerb::Status,
        Some(Verb::Init { path, repo }) => BrainVerb::Init { path, repo },
        Some(Verb::Sync { scheduled }) => BrainVerb::Sync { scheduled },
        Some(Verb::Open) => BrainVerb::Open,
        Some(Verb::Move { path }) => BrainVerb::Move { path },
        Some(Verb::Disconnect) => BrainVerb::Disconnect,
        Some(Verb::Schedule { state }) => BrainVerb::Schedule(state),
        Some(Verb::Pause) => BrainVerb::Pause,
        Some(Verb::Resume) => BrainVerb::Resume,
        Some(Verb::Auth {
            token,
            wecoap,
            clear,
            use_way,
            list,
        }) => BrainVerb::Auth {
            token_stdin: token.is_some(),
            wecoap,
            clear,
            use_way,
            list,
        },
        Some(Verb::Repos) => BrainVerb::Repos,
        Some(Verb::Notion { action }) => {
            BrainVerb::Connection(ConnectionName::Notion, notion_verb(action))
        }
        Some(Verb::Agents { state }) => BrainVerb::Agents(state),
        Some(Verb::Workflow { action }) => BrainVerb::Workflow(workflow_verb(action)),
        Some(Verb::Doctor) => BrainVerb::Doctor,
        Some(Verb::GitCredential { operation }) => BrainVerb::GitCredential { operation },
    };
    Ok(Invocation {
        debug: args.debug,
        command: Command::Brain(BrainAction {
            verb,
            json: args.json,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn action(argv: &[&str]) -> BrainAction {
        let args: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
        match parse(&args).unwrap().command {
            Command::Brain(action) => action,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn definition_is_consistent() {
        BrainArgs::command().debug_assert();
    }

    #[test]
    fn bare_brain_is_status() {
        assert_eq!(action(&[]).verb, BrainVerb::Status);
        assert!(action(&["status", "--json"]).json);
    }

    #[test]
    fn init_needs_a_path() {
        assert!(parse(&["init".into()]).is_err());
        assert_eq!(
            action(&["init", "/v", "--repo", "a/b"]).verb,
            BrainVerb::Init {
                path: PathBuf::from("/v"),
                repo: Some("a/b".into())
            }
        );
        assert_eq!(
            action(&["init", "/v"]).verb,
            BrainVerb::Init {
                path: PathBuf::from("/v"),
                repo: None
            }
        );
    }

    #[test]
    fn verbs_parse() {
        assert_eq!(action(&["disconnect"]).verb, BrainVerb::Disconnect);
        assert_eq!(
            action(&["move", "/new"]).verb,
            BrainVerb::Move {
                path: PathBuf::from("/new")
            }
        );
        assert!(parse(&["move".into()]).is_err(), "move needs a folder");
        assert_eq!(
            action(&["schedule", "on"]).verb,
            BrainVerb::Schedule(Switch::On)
        );
        assert_eq!(
            action(&["agents", "off"]).verb,
            BrainVerb::Agents(Switch::Off)
        );
        assert_eq!(
            action(&["sync", "--scheduled"]).verb,
            BrainVerb::Sync { scheduled: true }
        );
        assert_eq!(
            action(&["auth", "--token", "-"]).verb,
            BrainVerb::Auth {
                token_stdin: true,
                wecoap: false,
                clear: false,
                use_way: None,
                list: false,
            }
        );
        assert!(matches!(
            action(&["auth", "--use", "gh"]).verb,
            BrainVerb::Auth {
                use_way: Some(AuthChoice::Gh),
                ..
            }
        ));
        assert!(matches!(
            action(&["auth", "--list", "--json"]).verb,
            BrainVerb::Auth { list: true, .. }
        ));
        assert!(parse(&["auth".into(), "--use".into(), "github".into()]).is_err());
        assert!(
            parse(&[
                "auth".into(),
                "--use".into(),
                "gh".into(),
                "--wecoap".into()
            ])
            .is_err()
        );
        assert_eq!(action(&["repos", "--json"]).verb, BrainVerb::Repos);
        assert_eq!(
            action(&["notion", "connect", "--token", "-", "--root", "https://x"]).verb,
            BrainVerb::Connection(
                ConnectionName::Notion,
                ConnectionVerb::Connect {
                    token_stdin: true,
                    root: Some("https://x".into()),
                }
            )
        );
        assert_eq!(
            action(&["notion"]).verb,
            BrainVerb::Connection(ConnectionName::Notion, ConnectionVerb::Status)
        );
        assert_eq!(
            action(&["notion", "run-here", "--json"]).verb,
            BrainVerb::Connection(ConnectionName::Notion, ConnectionVerb::RunHere)
        );
        assert!(
            parse(&["excalidraw".into()]).is_err(),
            "Excalidraw was removed"
        );
        assert!(
            parse(&[
                "notion".into(),
                "connect".into(),
                "--token".into(),
                "ntn_x".into()
            ])
            .is_err(),
            "never on argv"
        );
        assert!(
            parse(&["auth".into(), "--token".into(), "ghp_x".into()]).is_err(),
            "never on argv"
        );
        assert!(parse(&["auth".into(), "--wecoap".into(), "--clear".into()]).is_err());
        assert_eq!(
            action(&["git-credential", "get"]).verb,
            BrainVerb::GitCredential {
                operation: "get".into()
            }
        );
        assert!(parse(&["schedule".into(), "maybe".into()]).is_err());
    }

    #[test]
    fn workflow_verbs_parse() {
        assert_eq!(
            action(&["workflow"]).verb,
            BrainVerb::Workflow(WorkflowVerb::List)
        );
        assert_eq!(
            action(&["workflow", "add", "reading-synthesis"]).verb,
            BrainVerb::Workflow(WorkflowVerb::Add {
                preset: "reading-synthesis".into()
            })
        );
        assert_eq!(
            action(&["workflow", "apply", "a", "--sha", "ab12", "--yes", "--json"]).verb,
            BrainVerb::Workflow(WorkflowVerb::Apply {
                name: "a".into(),
                sha: Some("ab12".into()),
                yes: true
            })
        );
        assert_eq!(
            action(&["workflow", "remove", "a", "--delete"]).verb,
            BrainVerb::Workflow(WorkflowVerb::Remove {
                name: "a".into(),
                delete: true
            })
        );
        assert!(parse(&["workflow".into(), "apply".into()]).is_err());
        assert_eq!(
            action(&["workflow", "run", "w", "--provider", "codex"]).verb,
            BrainVerb::Workflow(WorkflowVerb::Run {
                name: "w".into(),
                provider: Some("codex".into())
            })
        );
        assert_eq!(
            action(&[
                "workflow",
                "schedule",
                "w",
                "--repeat",
                "weekly",
                "--provider",
                "claude",
                "--day",
                "mon",
                "--at",
                "08:00"
            ])
            .verb,
            BrainVerb::Workflow(WorkflowVerb::Schedule {
                name: "w".into(),
                set: Some(ScheduleArgs {
                    provider: "claude".into(),
                    repeat: "weekly".into(),
                    at: Some("08:00".into()),
                    day: Some("mon".into()),
                    hours: None
                })
            })
        );
        assert_eq!(
            action(&["workflow", "schedule", "w", "--off"]).verb,
            BrainVerb::Workflow(WorkflowVerb::Schedule {
                name: "w".into(),
                set: None
            })
        );
        let args = |a: &[&str]| parse(&a.iter().map(|s| (*s).into()).collect::<Vec<String>>());
        assert!(args(&["workflow", "schedule", "w"]).is_err());
        assert!(args(&["workflow", "schedule", "w", "--repeat", "daily"]).is_err());
        assert!(args(&["workflow", "schedule", "w", "--off", "--hours", "2"]).is_err());
        assert_eq!(
            action(&[
                "workflow",
                "generate",
                "--provider",
                "codex",
                "--name",
                "p",
                "--",
                "-x said"
            ])
            .verb,
            BrainVerb::Workflow(WorkflowVerb::Generate {
                provider: "codex".into(),
                name: "p".into(),
                description: "-x said".into(),
                replace: false
            })
        );
    }
}
