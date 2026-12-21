//! `haryx brain schedule on|off`: `haryx brain sync` every two minutes, whether Obsidian and the
//! HaryX app are open or not. The same scheduler as wake ([`crate::wake::agent`]); Linux has no
//! installer and gets a systemd user timer and a crontab line to paste.

use std::path::Path;

use crate::wake::agent::Job;

pub const JOB: Job = Job {
    label: "dev.haryx.brain",
    task_name: r"\HaryX\Brain",
    description: "HaryX: sync the second brain with GitHub.",
    args: &["brain", "sync", "--scheduled"],
    interval_s: 120,
    task_file: "brain-task.xml",
    // A scheduled workflow runs inside the sync: up to 10 minutes for the agent, then the sync.
    time_limit_min: 20,
};

/// What to paste on Linux.
pub fn linux_instructions(exe: &Path) -> String {
    let exe = exe.to_string_lossy();
    let minutes = JOB.interval_s / 60;
    format!(
        "Linux has no installer for the background sync. Either paste these two files and enable \
the timer:

~/.config/systemd/user/haryx-brain.service
  [Unit]
  Description=HaryX second brain sync
  [Service]
  Type=oneshot
  ExecStart={exe} brain sync --scheduled

~/.config/systemd/user/haryx-brain.timer
  [Unit]
  Description=HaryX second brain sync every {minutes} minutes
  [Timer]
  OnBootSec=1min
  OnUnitActiveSec={minutes}min
  [Install]
  WantedBy=timers.target

  systemctl --user daemon-reload && systemctl --user enable --now haryx-brain.timer

or add this line with 'crontab -e':

  */{minutes} * * * * {exe} brain sync --scheduled
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wake::agent::plist;
    use crate::wake::task::task_xml;

    #[test]
    fn plist_runs_the_sync_every_two_minutes() {
        let text = plist(&JOB, Path::new("/opt/haryx"), Path::new("/l"), &[]);
        assert!(text.contains("<key>Label</key><string>dev.haryx.brain</string>"));
        assert!(text.contains(
            "<string>/opt/haryx</string>\n    <string>brain</string>\n    <string>sync</string>"
        ));
        assert!(text.contains("<integer>120</integer>"));
    }

    #[test]
    fn task_runs_the_sync_every_two_minutes() {
        let xml = task_xml(
            &JOB,
            Path::new(r"C:\h\haryxw.exe"),
            &[],
            "2026-12-14T00:00:00",
        );
        assert!(xml.contains("<Arguments>brain sync --scheduled</Arguments>"));
        assert!(xml.contains("<Interval>PT2M</Interval>"));
        assert!(xml.contains(r"<URI>\HaryX\Brain</URI>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT20M</ExecutionTimeLimit>"));
        assert!(xml.contains("sync the second brain"));
    }

    #[test]
    fn linux_lines_name_the_program() {
        let text = linux_instructions(Path::new("/home/u/.local/bin/haryx"));
        assert!(text.contains("ExecStart=/home/u/.local/bin/haryx brain sync --scheduled"));
        assert!(text.contains("*/2 * * * * /home/u/.local/bin/haryx brain sync --scheduled"));
        assert!(text.contains("OnUnitActiveSec=2min"));
    }
}
