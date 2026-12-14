//! Opening the vault in Obsidian. HaryX reads Obsidian's own vault list (`obsidian.json`) and never
//! writes it: Obsidian owns it and rewrites it while running.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths::HostOs;

pub const DOWNLOAD_URL: &str = "https://obsidian.md/download";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObsidianState {
    /// The vault is in Obsidian's vault list.
    Registered,
    /// Obsidian is installed but has never opened this folder.
    NotRegistered,
    NotInstalled,
}

/// Where Obsidian is looked for on this machine.
#[derive(Debug, Clone)]
pub struct ObsidianEnv {
    pub os: HostOs,
    pub home: PathBuf,
    /// `%APPDATA%` (Windows).
    pub app_data: Option<PathBuf>,
    /// `%LOCALAPPDATA%` (Windows).
    pub local_app_data: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    /// Where the app may be installed ([`default_apps`]).
    pub apps: Vec<PathBuf>,
}

impl ObsidianEnv {
    pub fn from_process(home: &Path) -> Self {
        let var = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let mut env = ObsidianEnv {
            os: HostOs::current(),
            home: home.to_path_buf(),
            app_data: var("APPDATA"),
            local_app_data: var("LOCALAPPDATA"),
            xdg_config_home: var("XDG_CONFIG_HOME"),
            apps: Vec::new(),
        };
        env.apps = default_apps(&env);
        env
    }

    /// Obsidian's config folder, which holds `obsidian.json`.
    pub fn config_dir(&self) -> PathBuf {
        match self.os {
            HostOs::MacOs => self.home.join("Library/Application Support/obsidian"),
            HostOs::Windows => self
                .app_data
                .clone()
                .unwrap_or_else(|| self.home.join("AppData/Roaming"))
                .join("obsidian"),
            _ => self
                .xdg_config_home
                .clone()
                .unwrap_or_else(|| self.home.join(".config"))
                .join("obsidian"),
        }
    }

    pub fn installed(&self) -> bool {
        self.config_dir().join("obsidian.json").is_file() || self.apps.iter().any(|p| p.exists())
    }
}

/// The app's usual install locations.
pub fn default_apps(env: &ObsidianEnv) -> Vec<PathBuf> {
    match env.os {
        HostOs::MacOs => vec![
            PathBuf::from("/Applications/Obsidian.app"),
            env.home.join("Applications/Obsidian.app"),
        ],
        HostOs::Windows => vec![
            env.local_app_data
                .clone()
                .unwrap_or_else(|| env.home.join("AppData/Local"))
                .join("Programs/Obsidian/Obsidian.exe"),
        ],
        _ => vec![
            PathBuf::from("/usr/bin/obsidian"),
            PathBuf::from("/opt/Obsidian/obsidian"),
            PathBuf::from("/var/lib/flatpak/exports/bin/md.obsidian.Obsidian"),
            env.home
                .join(".local/share/flatpak/exports/bin/md.obsidian.Obsidian"),
        ],
    }
}

/// The folders in `obsidian.json`'s `vaults`.
pub fn vault_paths(obsidian_json: &str) -> Vec<PathBuf> {
    let Ok(value) = serde_json::from_str::<Value>(obsidian_json) else {
        return Vec::new();
    };
    value
        .get("vaults")
        .and_then(Value::as_object)
        .map(|vaults| {
            vaults
                .values()
                .filter_map(|v| v.get("path").and_then(Value::as_str))
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Two spellings of one folder: compared resolved, and without case on macOS and Windows.
fn same_folder(a: &Path, b: &Path, os: HostOs) -> bool {
    let norm = |p: &Path| {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let text = crate::fsutil::strip_verbatim(&p)
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_owned();
        if matches!(os, HostOs::MacOs | HostOs::Windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    norm(a) == norm(b)
}

pub fn state(env: &ObsidianEnv, vault: Option<&Path>) -> ObsidianState {
    if !env.installed() {
        return ObsidianState::NotInstalled;
    }
    let text = std::fs::read_to_string(env.config_dir().join("obsidian.json")).unwrap_or_default();
    match vault {
        Some(vault)
            if vault_paths(&text)
                .iter()
                .any(|p| same_folder(p, vault, env.os)) =>
        {
            ObsidianState::Registered
        }
        _ => ObsidianState::NotRegistered,
    }
}

/// `obsidian://open?path=…`.
pub fn open_url(vault: &Path) -> String {
    let path = vault.to_string_lossy();
    let encoded: String = path
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("obsidian://open?path={encoded}")
}

/// What `brain open` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// The vault opened in Obsidian.
    Vault,
    /// Obsidian started; the user still has to add the folder with Open folder as vault.
    AppOnly,
    /// Obsidian is not installed; the download page opened.
    Download,
    /// Nothing could be started.
    Failed(String),
}

/// Open the vault, or the next best thing.
pub fn open(env: &ObsidianEnv, vault: &Path) -> Opened {
    let url = match state(env, Some(vault)) {
        ObsidianState::Registered => open_url(vault),
        ObsidianState::NotRegistered => {
            return if launch_app(env) {
                Opened::AppOnly
            } else {
                Opened::Failed("could not start Obsidian".into())
            };
        }
        ObsidianState::NotInstalled => {
            return if crate::account::browser::open(DOWNLOAD_URL) {
                Opened::Download
            } else {
                Opened::Failed(format!("could not open {DOWNLOAD_URL}"))
            };
        }
    };
    if open_with_os(&url) {
        Opened::Vault
    } else {
        Opened::Failed(format!("could not open {url}"))
    }
}

/// The OS opener on a URL, never `$BROWSER` (a browser does not take `obsidian://`).
fn open_with_os(url: &str) -> bool {
    use std::process::{Command, Stdio};
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/open");
        c.arg(url);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

fn launch_app(env: &ObsidianEnv) -> bool {
    use std::process::{Command, Stdio};
    let Some(app) = env.apps.iter().find(|p| p.exists()) else {
        // Installed somewhere else: the URL scheme still starts it.
        return open_with_os("obsidian://");
    };
    let mut cmd = if env.os == HostOs::MacOs {
        let mut c = Command::new("/usr/bin/open");
        c.arg("-a").arg(&app);
        c
    } else {
        Command::new(&app)
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(home: &Path, os: HostOs) -> ObsidianEnv {
        ObsidianEnv {
            os,
            home: home.to_path_buf(),
            app_data: Some(home.join("Roaming")),
            local_app_data: Some(home.join("Local")),
            xdg_config_home: None,
            apps: Vec::new(),
        }
    }

    fn write_list(env: &ObsidianEnv, vaults: &[&Path]) {
        let entries: serde_json::Map<String, Value> = vaults
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (
                    format!("id{i}"),
                    serde_json::json!({"path": p.to_string_lossy(), "ts": 1, "open": true}),
                )
            })
            .collect();
        let dir = env.config_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("obsidian.json"),
            serde_json::json!({"vaults": entries}).to_string(),
        )
        .unwrap();
    }

    #[test]
    fn the_three_cases() {
        let home = tempfile::tempdir().unwrap();
        let vault = home.path().join("Personal Vault");
        std::fs::create_dir_all(&vault).unwrap();
        for os in [HostOs::MacOs, HostOs::Windows, HostOs::Linux] {
            let e = env(home.path(), os);
            let _ = std::fs::remove_dir_all(e.config_dir());
            assert_eq!(
                state(&e, Some(&vault)),
                ObsidianState::NotInstalled,
                "{os:?}"
            );
            write_list(&e, &[&home.path().join("Other")]);
            assert_eq!(
                state(&e, Some(&vault)),
                ObsidianState::NotRegistered,
                "{os:?}"
            );
            write_list(&e, &[&home.path().join("Other"), &vault]);
            assert_eq!(state(&e, Some(&vault)), ObsidianState::Registered, "{os:?}");
            assert_eq!(state(&e, None), ObsidianState::NotRegistered);
        }
    }

    #[test]
    fn config_dirs_per_os() {
        let home = Path::new("/h");
        assert_eq!(
            env(home, HostOs::MacOs).config_dir(),
            Path::new("/h/Library/Application Support/obsidian")
        );
        assert_eq!(
            env(home, HostOs::Windows).config_dir(),
            Path::new("/h/Roaming/obsidian")
        );
        assert_eq!(
            env(home, HostOs::Linux).config_dir(),
            Path::new("/h/.config/obsidian")
        );
    }

    #[test]
    fn a_broken_list_has_no_vaults() {
        assert!(vault_paths("{oops").is_empty());
        assert!(vault_paths("{\"vaults\": 3}").is_empty());
    }

    #[test]
    fn the_url_encodes_spaces_and_unicode() {
        assert_eq!(
            open_url(Path::new("/Users/me/Documents/Personal Vault")),
            "obsidian://open?path=/Users/me/Documents/Personal%20Vault"
        );
        assert_eq!(
            open_url(Path::new("/a/Ghi chú")),
            "obsidian://open?path=/a/Ghi%20ch%C3%BA"
        );
    }
}
