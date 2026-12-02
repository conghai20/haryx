//! `statusLine` in Claude Code's `settings.json`: pointing it at the bridge, and putting back what
//! was there before.
//!
//! The user's earlier statusline is kept in `<store>/statusline.json`, keyed by the settings file it
//! came from, and the bridge runs it, so installing changes nothing the user sees. Uninstalling puts
//! it back. `haryx ai run` profiles share `settings.json` with `~/.claude` (a link), so one install
//! covers them; the key is the file the link resolves to.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::error::{Error, Result};
use crate::fsutil::{self, WriteOptions};
use crate::paths;
use crate::switcher::Switcher;

/// The arguments after the program that make up the bridge command.
pub const BRIDGE_ARGS: &str = "ai statusline run";

const STATE_FILE: &str = "statusline.json";

/// Whether the bridge is in a settings file, and what it runs besides.
#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub installed: bool,
    /// The `settings.json` read.
    pub settings: PathBuf,
    /// The statusline command there now.
    pub command: Option<String>,
    /// The statusline the bridge runs after storing usage (the user's own, from before).
    pub previous: Option<String>,
}

fn settings_path(switcher: &Switcher) -> PathBuf {
    paths::claude_config_home_in(switcher.path_env()).join("settings.json")
}

/// The state key for a settings file: where its links lead, so a profile's linked copy and
/// `~/.claude/settings.json` are one key.
fn key(settings: &Path) -> String {
    fsutil::canonicalize(settings)
        .unwrap_or_else(|_| settings.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn state_path(switcher: &Switcher) -> PathBuf {
    switcher.backup_dir().join(STATE_FILE)
}

fn read_object(path: &Path) -> Result<Map<String, Value>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(Error::Config(format!("can't read {}: {e}", path.display()))),
    };
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(Error::Config(format!(
            "{} is not a JSON object; fix it before changing the statusline",
            path.display()
        ))),
    }
}

fn write_object(path: &Path, object: &Map<String, Value>, mode: u32) -> Result<()> {
    let text = serde_json::to_string_pretty(object)
        .map_err(|e| Error::Config(format!("can't write {}: {e}", path.display())))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::Config(format!("can't create {}: {e}", dir.display())))?;
    }
    fsutil::atomic_write_text(
        path,
        &format!("{text}\n"),
        WriteOptions {
            mode,
            follow_symlinks: true,
        },
    )
    .map_err(|e| Error::Config(format!("can't write {}: {e}", path.display())))
}

/// The settings file's own permission bits, so rewriting it leaves them as they were.
fn mode_of(path: &Path) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            return meta.permissions().mode() & 0o777;
        }
    }
    let _ = path;
    0o644
}

/// The command in a `statusLine` value.
pub fn command_of(status_line: Option<&Value>) -> Option<String> {
    status_line?
        .get("command")?
        .as_str()
        .filter(|c| !c.trim().is_empty())
        .map(str::to_owned)
}

/// Whether a statusline command is the bridge (any haryx install of it).
pub fn is_bridge(command: &str) -> bool {
    command.trim_end().ends_with(BRIDGE_ARGS)
}

/// The bridge command for the haryx at `exe`: a Homebrew keg path becomes the stable
/// `<prefix>/bin/haryx` link, which survives upgrades; Windows paths use `/`, which both Git Bash
/// and cmd accept; a path with a space is quoted.
pub fn bridge_command(exe: &Path) -> String {
    let mut path = exe.to_string_lossy().into_owned();
    if let Some(i) = path.find("/Cellar/") {
        let name = exe
            .file_name()
            .map_or("haryx".into(), |n| n.to_string_lossy().into_owned());
        path = format!("{}/bin/{name}", &path[..i]);
    }
    if cfg!(windows) {
        path = path.replace('\\', "/");
    }
    if path.contains(' ') {
        path = format!("\"{path}\"");
    }
    format!("{path} {BRIDGE_ARGS}")
}

/// Point `settings` at the bridge; returns the `statusLine` it replaced (`Null` for none), or
/// `None` when the bridge was already there.
pub fn apply_install(settings: &mut Map<String, Value>, command: &str) -> Option<Value> {
    let current = settings.get("statusLine");
    if command_of(current).is_some_and(|c| is_bridge(&c)) {
        return None;
    }
    let previous = current.cloned().unwrap_or(Value::Null);
    settings.insert(
        "statusLine".into(),
        json!({"type": "command", "command": command, "padding": 0}),
    );
    Some(previous)
}

/// Put `previous` back when the bridge is there; returns whether `settings` changed.
pub fn apply_uninstall(settings: &mut Map<String, Value>, previous: Option<&Value>) -> bool {
    if !command_of(settings.get("statusLine")).is_some_and(|c| is_bridge(&c)) {
        return false;
    }
    match previous.filter(|p| !p.is_null()) {
        Some(p) => settings.insert("statusLine".into(), p.clone()),
        None => settings.remove("statusLine"),
    };
    true
}

/// Install the bridge in the session config home's `settings.json`.
pub fn install(switcher: &Switcher) -> Result<Installed> {
    let exe = std::env::current_exe()
        .map_err(|e| Error::Config(format!("can't find this haryx: {e}")))?;
    let settings_file = settings_path(switcher);
    let mut settings = read_object(&settings_file)?;
    if let Some(previous) = apply_install(&mut settings, &bridge_command(&exe)) {
        let state_file = state_path(switcher);
        let mut state = read_object(&state_file)?;
        let mut kept = state
            .get("previous")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        kept.insert(key(&settings_file), previous);
        state.insert("previous".into(), Value::Object(kept));
        write_object(&state_file, &state, 0o600)?;
        write_object(&settings_file, &settings, mode_of(&settings_file))?;
    }
    status(switcher)
}

/// Take the bridge out of `settings.json`, putting back the statusline that was there before.
pub fn uninstall(switcher: &Switcher) -> Result<Installed> {
    let settings_file = settings_path(switcher);
    let state_file = state_path(switcher);
    let mut state = read_object(&state_file)?;
    let mut kept = state
        .get("previous")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let previous = kept.remove(&key(&settings_file));
    let mut settings = read_object(&settings_file)?;
    if apply_uninstall(&mut settings, previous.as_ref()) {
        write_object(&settings_file, &settings, mode_of(&settings_file))?;
    }
    state.insert("previous".into(), Value::Object(kept));
    write_object(&state_file, &state, 0o600)?;
    status(switcher)
}

/// The previous statusline command for the session config home, which the bridge runs.
pub fn previous_command(switcher: &Switcher) -> Option<String> {
    let state = read_object(&state_path(switcher)).ok()?;
    let previous = state.get("previous")?.get(key(&settings_path(switcher)))?;
    command_of(Some(previous)).filter(|c| !is_bridge(c))
}

/// Whether the bridge is installed in the session config home's `settings.json`.
pub fn status(switcher: &Switcher) -> Result<Installed> {
    let settings_file = settings_path(switcher);
    let command = command_of(read_object(&settings_file)?.get("statusLine"));
    Ok(Installed {
        installed: command.as_deref().is_some_and(is_bridge),
        previous: previous_command(switcher),
        settings: settings_file,
        command,
    })
}
