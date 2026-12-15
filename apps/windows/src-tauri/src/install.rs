//! Installing a coding tool in HaryX's own install window: the installer runs on the pseudo-terminal
//! machinery the sign-in window uses (`login.rs`), so the window shows its live output, takes an
//! answer when it asks something, and can cancel it. The macOS app does the same.
//!
//! The commands are fixed here, the one place they are written: the UI names the tool, never the
//! command.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// `haryx ai doctor`'s Windows install command for Claude Code, run by Windows PowerShell.
const INSTALL_CLAUDE: &str = "irm https://claude.ai/install.ps1 | iex";

/// A tool the install window can install.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    /// Anthropic's Claude Code installer for Windows (what `haryx ai doctor` reports).
    Claude,
    /// `haryx ai --provider gemini install`: npm's Gemini CLI package, which the CLI picks.
    Gemini,
    /// `haryx ai --provider antigravity install`: Antigravity CLI, the way the CLI picks.
    Antigravity,
    Skill(Skill),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Skill {
    Install {
        source: String,
        names: Vec<String>,
        agents: Vec<String>,
    },
    Update(String),
    Remove(String),
    Adopt {
        name: String,
        source: String,
    },
}

impl Skill {
    fn args(&self) -> Vec<String> {
        match self {
            Self::Install {
                source,
                names,
                agents,
            } => {
                let mut args = vec!["install".into(), source.clone()];
                for name in names {
                    args.extend(["--skill".into(), name.clone()]);
                }
                for agent in agents {
                    args.extend(["--to".into(), agent.clone()]);
                }
                args
            }
            Self::Update(name) => vec!["update".into(), name.clone()],
            Self::Remove(name) => vec!["remove".into(), name.clone(), "--yes".into()],
            Self::Adopt { name, source } => {
                vec!["adopt".into(), name.clone(), source.clone(), "--yes".into()]
            }
        }
    }
}

impl Tool {
    /// The name the window and its messages use.
    pub fn name(&self) -> &'static str {
        match self {
            Tool::Claude => "Claude Code",
            Tool::Skill(_) => "skills",
            Tool::Gemini => "Gemini CLI",
            Tool::Antigravity => "Antigravity CLI",
        }
    }

    /// The install window's title.
    pub fn title(&self) -> String {
        if let Tool::Skill(action) = self {
            return match action {
                Skill::Install { .. } => "Install skills".into(),
                Skill::Update(n) => format!("Update {n}"),
                Skill::Remove(n) => format!("Remove {n}"),
                Skill::Adopt { name, .. } => format!("Adopt {name}"),
            };
        }
        format!("Install {}", self.name())
    }

    /// The installer's argv, program first. `haryx` is the bundled CLI.
    pub fn argv(&self, haryx: &Path) -> Vec<String> {
        let provider = |name: &str| {
            vec![
                haryx.to_string_lossy().into_owned(),
                "ai".into(),
                "--provider".into(),
                name.into(),
                "install".into(),
            ]
        };
        match self {
            Tool::Skill(action) => {
                let mut args = vec![
                    haryx.to_string_lossy().into_owned(),
                    "ai".into(),
                    "profile".into(),
                    "agents".into(),
                ];
                args.extend(action.args());
                args
            }
            Tool::Claude => vec![
                "powershell.exe".into(),
                "-NoProfile".into(),
                "-Command".into(),
                INSTALL_CLAUDE.into(),
            ],
            Tool::Gemini => provider("gemini"),
            Tool::Antigravity => provider("antigravity"),
        }
    }

    /// The line shown once the installer exited 0.
    pub fn succeeded_message(&self) -> String {
        if matches!(self, Self::Skill(_)) {
            return "Skill operation completed.".into();
        }
        format!("{} is installed.", self.name())
    }
}

/// The line shown when the installer exited with an error. `code` is `None` when its exit status
/// could not be read.
pub fn failed_message(code: Option<u32>) -> String {
    match code {
        Some(code) => {
            format!("The installer stopped (exit code {code}). Its output below says why.")
        }
        None => "The installer stopped. Its output below says why.".to_string(),
    }
}

/// The line shown when the install was cancelled.
pub const CANCELLED_MESSAGE: &str =
    "Install cancelled. Anything the installer already did is kept.";

#[cfg(test)]
mod tests {
    use super::*;

    const HARYX: &str = r"C:\Users\o'neil\bin\haryx.exe";

    #[test]
    fn skill_commands() {
        let tool: Tool = serde_json::from_str(
            r#"{"skill":{"install":{"source":"a/b","names":["demo"],"agents":["copilot"]}}}"#,
        )
        .unwrap();
        assert_eq!(
            tool.argv(Path::new(HARYX)),
            [
                HARYX, "ai", "profile", "agents", "install", "a/b", "--skill", "demo", "--to",
                "copilot"
            ]
        );
        assert_eq!(
            Skill::Remove("demo".into()).args(),
            ["remove", "demo", "--yes"]
        );
        assert_eq!(Skill::Update("demo".into()).args(), ["update", "demo"]);
        assert_eq!(
            Skill::Adopt {
                name: "demo".into(),
                source: "a/b".into()
            }
            .args(),
            ["adopt", "demo", "a/b", "--yes"]
        );
    }

    #[test]
    fn claude_runs_anthropics_powershell_installer() {
        assert_eq!(
            Tool::Claude.argv(Path::new(HARYX)),
            [
                "powershell.exe",
                "-NoProfile",
                "-Command",
                "irm https://claude.ai/install.ps1 | iex"
            ]
        );
    }

    #[test]
    fn gemini_and_antigravity_run_haryx_install() {
        assert_eq!(
            Tool::Gemini.argv(Path::new(HARYX)),
            [HARYX, "ai", "--provider", "gemini", "install"]
        );
        assert_eq!(
            Tool::Antigravity.argv(Path::new(HARYX)),
            [HARYX, "ai", "--provider", "antigravity", "install"]
        );
    }

    #[test]
    fn tools_come_from_the_ui_by_name() {
        for (json, tool) in [
            (r#""claude""#, Tool::Claude),
            (r#""gemini""#, Tool::Gemini),
            (r#""antigravity""#, Tool::Antigravity),
        ] {
            assert_eq!(serde_json::from_str::<Tool>(json).unwrap(), tool);
        }
        assert!(serde_json::from_str::<Tool>(r#""rm -rf""#).is_err());
    }

    #[test]
    fn titles_and_outcomes_name_the_tool() {
        assert_eq!(Tool::Claude.title(), "Install Claude Code");
        assert_eq!(Tool::Gemini.title(), "Install Gemini CLI");
        assert_eq!(Tool::Antigravity.title(), "Install Antigravity CLI");
        assert_eq!(Tool::Gemini.succeeded_message(), "Gemini CLI is installed.");
        assert_eq!(
            failed_message(Some(1)),
            "The installer stopped (exit code 1). Its output below says why."
        );
        assert_eq!(
            failed_message(None),
            "The installer stopped. Its output below says why."
        );
    }
}
