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
    Excalidraw,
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
    /// An excalidraw.com share link into `drawings/`.
    Import {
        link: String,
        name: Option<String>,
    },
    /// A vault drawing up to excalidraw.com, as a new share link.
    Share {
        path: PathBuf,
    },
    Agents(Switch),
    Doctor,
    GitCredential {
        operation: String,
    },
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
    subcommand_value_name = "{status,init,sync,open,move,disconnect,schedule,pause,resume,auth,repos,notion,excalidraw,import,share,agents,doctor}",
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
    /// Keep an Excalidraw+ workspace in step with the vault's excalidraw/ folder
    Excalidraw {
        #[command(subcommand)]
        action: Option<ExcalidrawVerb>,
    },
    /// Save an excalidraw.com share link's drawing in drawings/
    Import {
        /// https://excalidraw.com/#json=<id>,<key>
        #[arg(value_name = "LINK")]
        link: String,
        /// The file name (default: the link's id)
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    /// Upload a vault drawing (.excalidraw) to excalidraw.com and print its share link
    Share {
        #[arg(value_name = "PATH")]
        path: PathBuf,
    },
    /// Tell your installed AI agents about the vault (a second-brain skill), or stop
    Agents {
        #[arg(value_enum)]
        state: Switch,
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
enum ExcalidrawVerb {
    /// Connect an Excalidraw+ workspace with an API key (stdin)
    Connect {
        /// Read the API key from stdin ('-'); kept like other HaryX secrets
        #[arg(long, value_name = "-", value_parser = ["-"])]
        key: Option<String>,
    },
    /// Stop syncing Excalidraw+; the drawings and the scenes stay
    Disconnect,
    /// Sync Excalidraw+ from this machine from now on
    RunHere,
    /// The connection's state (the default)
    Status,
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

fn excalidraw_verb(v: Option<ExcalidrawVerb>) -> ConnectionVerb {
    match v {
        None | Some(ExcalidrawVerb::Status) => ConnectionVerb::Status,
        Some(ExcalidrawVerb::Connect { key }) => ConnectionVerb::Connect {
            token_stdin: key.is_some(),
            root: None,
        },
        Some(ExcalidrawVerb::Disconnect) => ConnectionVerb::Disconnect,
        Some(ExcalidrawVerb::RunHere) => ConnectionVerb::RunHere,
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
  echo \"$NOTION_TOKEN\" | {prog} brain notion connect --token - --root https://www.notion.so/Brain-1429989fe8ac4effbc8f57f56486db54
  {prog} brain import \"https://excalidraw.com/#json=abc,def\"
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
        Some(Verb::Excalidraw { action }) => {
            BrainVerb::Connection(ConnectionName::Excalidraw, excalidraw_verb(action))
        }
        Some(Verb::Import { link, name }) => BrainVerb::Import { link, name },
        Some(Verb::Share { path }) => BrainVerb::Share { path },
        Some(Verb::Agents { state }) => BrainVerb::Agents(state),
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
            action(&["excalidraw", "run-here", "--json"]).verb,
            BrainVerb::Connection(ConnectionName::Excalidraw, ConnectionVerb::RunHere)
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
        assert_eq!(
            action(&[
                "import",
                "https://excalidraw.com/#json=a,b",
                "--name",
                "Flow"
            ])
            .verb,
            BrainVerb::Import {
                link: "https://excalidraw.com/#json=a,b".into(),
                name: Some("Flow".into())
            }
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
}
