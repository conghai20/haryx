//! Where the agents live on this machine: the home folder, the variables that move an agent's home,
//! and how an installed agent is told from one that is not.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use super::spec::{self, AgentId};
use crate::paths::{self, HostOs, PathEnv};

/// A snapshot of what the readers look at, so tests can point it at a fixture home.
#[derive(Clone, Debug)]
pub struct AgentEnv {
    pub home: PathBuf,
    pub os: HostOs,
    /// `~/.claude` (or `CLAUDE_CONFIG_DIR`).
    pub claude_home: PathBuf,
    /// `~/.claude.json`.
    pub claude_json: PathBuf,
    pub codex_home: Option<OsString>,
    pub gemini_cli_home: Option<OsString>,
    pub copilot_home: Option<OsString>,
    pub xdg_config_home: Option<OsString>,
    /// `%APPDATA%` (Windows).
    pub app_data: Option<OsString>,
    /// `%LOCALAPPDATA%` (Windows).
    pub local_app_data: Option<OsString>,
    pub path_var: Option<OsString>,
    /// Folders that hold `.app` bundles (macOS).
    pub app_dirs: Vec<PathBuf>,
    /// Also look in system-wide program folders (`/opt/homebrew/bin`, `/usr/local/bin`). Off for a
    /// fixture home, so a test does not see what this machine has installed.
    pub system_dirs: bool,
}

impl AgentEnv {
    /// This process's environment.
    pub fn from_process() -> crate::Result<Self> {
        let path_env = PathEnv::from_process()?;
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let mut env = Self::with_path_env(&path_env);
        env.codex_home = var("CODEX_HOME");
        env.gemini_cli_home = var("GEMINI_CLI_HOME");
        env.copilot_home = var("COPILOT_HOME");
        env.xdg_config_home = var("XDG_CONFIG_HOME");
        env.app_data = var("APPDATA");
        env.local_app_data = var("LOCALAPPDATA");
        env.path_var = var("PATH");
        if env.os == HostOs::MacOs {
            env.app_dirs = vec![
                PathBuf::from("/Applications"),
                env.home.join("Applications"),
            ];
        }
        env.system_dirs = true;
        Ok(env)
    }

    /// Only a home and the Claude paths it implies: no variables, no `PATH`, no system folders.
    pub fn with_path_env(path_env: &PathEnv) -> Self {
        let home = path_env.home.clone();
        AgentEnv {
            claude_home: paths::claude_config_home_in(path_env),
            claude_json: paths::global_config_path_in(path_env),
            home,
            os: path_env.os,
            codex_home: None,
            gemini_cli_home: None,
            copilot_home: None,
            xdg_config_home: None,
            app_data: None,
            local_app_data: None,
            path_var: None,
            app_dirs: Vec::new(),
            system_dirs: false,
        }
    }

    /// `~/.agents/skills`, the folder `npx skills` writes and several agents read.
    pub fn agents_skills(&self) -> PathBuf {
        self.home.join(".agents").join("skills")
    }

    /// `XDG_CONFIG_HOME`, else `~/.config` (OpenCode and Devin use it on every OS).
    pub fn config_dir(&self) -> PathBuf {
        self.xdg_config_home
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join(".config"))
    }

    /// `%APPDATA%`, else `~/AppData/Roaming`.
    pub fn roaming(&self) -> PathBuf {
        self.app_data
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join("AppData").join("Roaming"))
    }

    /// `%LOCALAPPDATA%`, else `~/AppData/Local`.
    pub fn local(&self) -> PathBuf {
        self.local_app_data
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join("AppData").join("Local"))
    }

    /// A path under the home folder written `~/…`, with `/` separators; any other path as is.
    pub fn tilde(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~/{}", rest.to_string_lossy().replace('\\', "/")),
            Err(_) => path.to_string_lossy().into_owned(),
        }
    }

    /// The agent's program is on `PATH` or in a folder its installer uses, or its desktop app is
    /// installed.
    pub fn is_installed(&self, id: AgentId) -> bool {
        let bins = spec::binaries(id);
        bins.iter().any(|b| self.find_program(b).is_some())
            || spec::app_paths(id, self).iter().any(|p| p.exists())
    }

    /// `name` on `PATH`, then in the folders installers commonly use (an app opened from the desktop
    /// may have a shorter `PATH` than a terminal).
    pub fn find_program(&self, name: &str) -> Option<PathBuf> {
        let name = OsStr::new(name);
        let on_path = self
            .path_var
            .as_deref()
            .and_then(|p| crate::spawn::resolve(name, Some(p)))
            .filter(|p| p.is_file());
        on_path.or_else(|| {
            self.fallback_bin_dirs().into_iter().find_map(|dir| {
                crate::spawn::resolve(name, Some(dir.as_os_str())).filter(|p| p.is_file())
            })
        })
    }

    fn fallback_bin_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![
            self.home.join(".local").join("bin"),
            self.home.join(".bun").join("bin"),
            self.home.join(".npm-global").join("bin"),
            self.home.join(".opencode").join("bin"),
        ];
        match self.os {
            HostOs::Windows => dirs.extend([
                self.roaming().join("npm"),
                self.local().join("agy").join("bin"),
            ]),
            _ if self.system_dirs => {
                dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from))
            }
            _ => {}
        }
        dirs
    }
}
