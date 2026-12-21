//! What runs a HaryX command on a timer: a user LaunchAgent on macOS, a per-user Task Scheduler task
//! on Windows ([`super::task`]). [`WAKE`] runs `haryx ai wake run --once` every minute; the second
//! brain's sync is another [`Job`] (`crate::brain`).

use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::Command;

#[cfg(not(windows))]
use crate::error::Error;
use crate::error::Result;
#[cfg(not(windows))]
use crate::fsutil::{WriteOptions, atomic_write_text};

/// One scheduled command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Job {
    /// The launchd label (macOS).
    pub label: &'static str,
    /// The task's path in Task Scheduler (Windows).
    pub task_name: &'static str,
    /// The task's description in Task Scheduler.
    pub description: &'static str,
    /// The arguments after the program.
    pub args: &'static [&'static str],
    /// Seconds between runs. launchd folds runs missed during sleep into one after wake.
    pub interval_s: u32,
    /// The task definition written beside the log (Windows).
    pub task_file: &'static str,
    /// Minutes Task Scheduler lets one run take before stopping it (Windows).
    pub time_limit_min: u32,
}

pub const WAKE: Job = Job {
    label: "dev.haryx.wake",
    task_name: r"\HaryX\Wake",
    description: "HaryX: restart the 5-hour window of opted-in accounts when it resets.",
    args: &["ai", "wake", "run", "--once"],
    interval_s: 60,
    task_file: "wake-task.xml",
    time_limit_min: 5,
};
/// Environment variables the agent carries over so it reads the same store as the shell.
const CARRIED_ENV: &[&str] = &["HARYX_HOME", "CLAUDE_CONFIG_DIR", "XDG_DATA_HOME"];

pub fn plist_path(home: &Path, job: &Job) -> PathBuf {
    home.join("Library/LaunchAgents")
        .join(format!("{}.plist", job.label))
}

/// XML-escape element text, dropping characters XML 1.0 cannot carry (they would make launchd
/// reject the plist).
fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The plist text for `job` run by `exe`, carrying `env` pairs.
pub fn plist(job: &Job, exe: &Path, log: &Path, env: &[(String, String)]) -> String {
    let env_block = if env.is_empty() {
        String::new()
    } else {
        let pairs: String = env
            .iter()
            .map(|(k, v)| {
                format!(
                    "    <key>{}</key><string>{}</string>\n",
                    escape(k),
                    escape(v)
                )
            })
            .collect();
        format!("  <key>EnvironmentVariables</key>\n  <dict>\n{pairs}  </dict>\n")
    };
    let args: String = std::iter::once(exe.to_string_lossy().into_owned())
        .chain(job.args.iter().map(|a| (*a).to_owned()))
        .map(|a| format!("    <string>{}</string>\n", escape(&a)))
        .collect();
    let log = escape(&log.to_string_lossy());
    let label = escape(job.label);
    let interval = job.interval_s;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{label}</string>
  <key>ProgramArguments</key>
  <array>
{args}  </array>
  <key>StartInterval</key><integer>{interval}</integer>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Background</string>
  <key>LowPriorityIO</key><true/>
  <key>StandardErrorPath</key><string>{log}</string>
{env_block}</dict>
</plist>
"#
    )
}

fn carried_env() -> Vec<(String, String)> {
    CARRIED_ENV
        .iter()
        .filter_map(|k| std::env::var(k).ok().map(|v| ((*k).to_string(), v)))
        .collect()
}

#[cfg(unix)]
fn domain() -> String {
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    format!("gui/{uid}")
}

/// Never reached: every caller runs `require_macos` first.
#[cfg(not(any(unix, windows)))]
fn domain() -> String {
    String::new()
}

#[cfg(not(windows))]
fn launchctl(args: &[&str]) -> Result<std::process::Output> {
    Command::new("/bin/launchctl")
        .args(args)
        .output()
        .map_err(|e| Error::General(format!("cannot run launchctl: {e}")))
}

#[cfg(not(windows))]
fn require_macos() -> Result<()> {
    if cfg!(target_os = "macos") {
        Ok(())
    } else {
        Err(Error::General(
            "scheduled tasks run on macOS and Windows; elsewhere run the command from a systemd timer \
             or cron"
                .into(),
        ))
    }
}

pub fn is_installed(home: &Path, job: &Job) -> bool {
    #[cfg(windows)]
    {
        let _ = home;
        windows::is_installed(job)
    }
    #[cfg(not(windows))]
    plist_path(home, job).is_file()
}

/// Write the plist and (re)load it (macOS), or register the scheduled task (Windows). Returns the file
/// that defines it.
pub fn install(home: &Path, job: &Job, exe: &Path, log: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    {
        let _ = home;
        windows::install(job, exe, log)
    }
    #[cfg(not(windows))]
    launchd_install(home, job, exe, log)
}

#[cfg(not(windows))]
fn launchd_install(home: &Path, job: &Job, exe: &Path, log: &Path) -> Result<PathBuf> {
    require_macos()?;
    let path = plist_path(home, job);
    let dir = path.parent().unwrap_or(home);
    std::fs::create_dir_all(dir)
        .map_err(|e| Error::General(format!("cannot create {}: {e}", dir.display())))?;
    atomic_write_text(
        &path,
        &plist(job, exe, log, &carried_env()),
        WriteOptions {
            mode: 0o644,
            ..WriteOptions::default()
        },
    )
    .map_err(|e| Error::General(format!("cannot write {}: {e}", path.display())))?;
    let target = format!("{}/{}", domain(), job.label);
    let _ = launchctl(&["bootout", &target]);
    let out = launchctl(&["bootstrap", &domain(), &path.to_string_lossy()])?;
    if !out.status.success() {
        return Err(Error::General(format!(
            "launchctl bootstrap failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(path)
}

/// Unload and remove the agent. Returns whether a plist was there.
pub fn uninstall(home: &Path, job: &Job) -> Result<bool> {
    #[cfg(windows)]
    {
        let _ = home;
        windows::uninstall(job)
    }
    #[cfg(not(windows))]
    launchd_uninstall(home, job)
}

#[cfg(not(windows))]
fn launchd_uninstall(home: &Path, job: &Job) -> Result<bool> {
    require_macos()?;
    let path = plist_path(home, job);
    let target = format!("{}/{}", domain(), job.label);
    let _ = launchctl(&["bootout", &target]);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::General(format!(
            "cannot remove {}: {e}",
            path.display()
        ))),
    }
}

#[cfg(windows)]
mod windows {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::super::task::{WINDOWLESS_EXE, task_xml, utf16_bytes};
    use super::{Job, carried_env};
    use crate::error::{Error, Result};
    use crate::fsutil::{WriteOptions, atomic_write_bytes};

    fn schtasks(args: &[&str]) -> Result<std::process::Output> {
        Command::new("schtasks.exe")
            .args(args)
            .output()
            .map_err(|e| Error::General(format!("cannot run schtasks: {e}")))
    }

    pub fn is_installed(job: &Job) -> bool {
        schtasks(&["/Query", "/TN", job.task_name]).is_ok_and(|o| o.status.success())
    }

    /// `haryxw.exe` beside `exe` when it is there, so no console window opens each minute.
    fn tick_exe(exe: &Path) -> PathBuf {
        let windowless = exe.with_file_name(WINDOWLESS_EXE);
        if windowless.is_file() {
            windowless
        } else {
            log::warn!(
                "{} not found next to {}; the scheduled task runs the console build",
                WINDOWLESS_EXE,
                exe.display()
            );
            exe.to_path_buf()
        }
    }

    pub fn install(job: &Job, exe: &Path, log: &Path) -> Result<PathBuf> {
        let dir = log.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)
            .map_err(|e| Error::General(format!("cannot create {}: {e}", dir.display())))?;
        let start = jiff::Zoned::now().strftime("%Y-%m-%dT%H:%M:00").to_string();
        let xml = task_xml(job, &tick_exe(exe), &carried_env(), &start);
        let path = dir.join(job.task_file);
        atomic_write_bytes(&path, &utf16_bytes(&xml), WriteOptions::default())
            .map_err(|e| Error::General(format!("cannot write {}: {e}", path.display())))?;
        let xml_arg = path.to_string_lossy();
        let out = schtasks(&["/Create", "/TN", job.task_name, "/XML", &xml_arg, "/F"])?;
        if !out.status.success() {
            return Err(Error::General(format!(
                "schtasks /Create failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(path)
    }

    pub fn uninstall(job: &Job) -> Result<bool> {
        if !is_installed(job) {
            return Ok(false);
        }
        let out = schtasks(&["/Delete", "/TN", job.task_name, "/F"])?;
        if !out.status.success() {
            return Err(Error::General(format!(
                "schtasks /Delete failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_runs_once_every_minute() {
        let text = plist(&WAKE, Path::new("/opt/haryx"), Path::new("/tmp/w.log"), &[]);
        assert!(text.contains("<string>/opt/haryx</string>"));
        assert!(text.contains("<string>--once</string>"));
        assert!(text.contains("<integer>60</integer>"));
        assert!(!text.contains("EnvironmentVariables"));
    }

    #[test]
    fn plist_escapes_and_carries_env() {
        let env = vec![("HARYX_HOME".to_string(), "/a&b".to_string())];
        let text = plist(&WAKE, Path::new("/x<y>\u{1}"), Path::new("/l"), &env);
        assert!(text.contains("/x&lt;y&gt;"));
        assert!(text.contains("<key>HARYX_HOME</key><string>/a&amp;b</string>"));
    }

    #[test]
    fn plist_path_is_under_launch_agents() {
        assert_eq!(
            plist_path(Path::new("/Users/u"), &WAKE),
            PathBuf::from("/Users/u/Library/LaunchAgents/dev.haryx.wake.plist")
        );
    }
}
