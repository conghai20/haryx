//! `haryx ai profile` end to end: two sandboxed machines (temp HOME + HARYX_HOME each), a fake `claude`
//! on PATH that records plugin installs, export on one and import/apply on the other.

#[cfg(unix)]
#[path = "common/exec.rs"]
mod exec;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

const SECRET: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";

struct Machine {
    dir: TempDir,
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

/// The stub line that appends its arguments to `log`, one call per line.
fn log_args(log: &Path) -> String {
    if cfg!(windows) {
        format!("echo %*>> \"{}\"", log.display())
    } else {
        format!("echo \"$@\" >> '{}'", log.display())
    }
}

impl Machine {
    fn new() -> Self {
        let m = Machine {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(m.claude()).unwrap();
        std::fs::create_dir_all(m.bin()).unwrap();
        let log = m.dir.path().join("claude-calls.log");
        m.stub("npx", "");
        m.stub("claude", &log_args(&log));
        m
    }

    /// A fake program on this machine's PATH: a `/bin/sh` script, or a `.cmd` on Windows.
    fn stub(&self, name: &str, body: &str) {
        #[cfg(unix)]
        {
            exec::write_exec(&self.bin().join(name), &format!("#!/bin/sh\n{body}\n"));
        }
        #[cfg(windows)]
        std::fs::write(
            self.bin().join(format!("{name}.cmd")),
            format!("@echo off\r\n{body}\r\n"),
        )
        .unwrap();
    }

    fn home(&self) -> PathBuf {
        // Canonical, so the home text matches the paths written into files (macOS /var -> /private/var),
        // without Windows' `\\?\` prefix.
        haryx_core::fsutil::canonicalize(self.dir.path()).unwrap()
    }

    /// The stubs first, then the system folders a hook or MCP check may need.
    fn path_var(&self) -> std::ffi::OsString {
        let system: Vec<PathBuf> = if cfg!(windows) {
            std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .map(|root| vec![root.join("System32"), root])
                .unwrap_or_default()
        } else {
            vec!["/usr/bin".into(), "/bin".into()]
        };
        std::env::join_paths(std::iter::once(self.bin()).chain(system)).unwrap()
    }

    fn claude(&self) -> PathBuf {
        self.dir.path().join(".claude")
    }

    fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.claude().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.claude().join(rel)).unwrap()
    }

    fn claude_json(&self) -> Value {
        let text = std::fs::read_to_string(self.home().join(".claude.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("claude-calls.log")).unwrap_or_default()
    }

    fn run_env(&self, argv: &[&str], extra: &[(&str, &str)]) -> Run {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_haryx"));
        cmd.arg("ai")
            .arg("profile")
            .args(argv)
            .env("HOME", self.home())
            .env("HARYX_HOME", self.home().join("store"))
            .env("PATH", self.path_var())
            .env_remove("XDG_DATA_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("HARYX_PROFILE_PASSPHRASE")
            .stdin(Stdio::null());
        for (k, v) in extra {
            cmd.env(k, v);
        }
        let output = cmd.output().unwrap();
        Run {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn ok(&self, argv: &[&str]) -> Run {
        self.ok_env(argv, &[])
    }

    fn ok_env(&self, argv: &[&str], extra: &[(&str, &str)]) -> Run {
        let run = self.run_env(argv, extra);
        assert_eq!(
            run.code, 0,
            "{argv:?}\nstdout: {}\nstderr: {}",
            run.out, run.err
        );
        run
    }

    /// A setup with a skill, a hook script, settings with hooks, an MCP server holding a secret, a
    /// plugin, history and a project folder named after the home.
    fn seed(&self) {
        let home = self.home();
        let home = home.display();
        self.write("skills/review/SKILL.md", "# review\n");
        self.write(
            "hooks/check.sh",
            &format!("#!/bin/sh\ncat {home}/.claude/CLAUDE.md\n"),
        );
        self.write("CLAUDE.md", "be brief\n");
        self.write(
            "settings.json",
            &json!({
                "model": "opus",
                "permissions": {"allow": ["Bash(ls)"]},
                "hooks": {"Stop": [{"hooks": [{"type": "command", "command": format!("{home}/.claude/hooks/check.sh")}]}]}
            })
            .to_string(),
        );
        std::fs::write(
            self.home().join(".claude.json"),
            json!({
                "userID": "machine-a",
                "mcpServers": {"gh": {"command": "npx", "args": ["-y", "gh-mcp"], "env": {"GITHUB_TOKEN": SECRET}}}
            })
            .to_string(),
        )
        .unwrap();
        self.write(
            "plugins/installed_plugins.json",
            &json!({"version": 2, "plugins": {"tool@market": [{"version": "1.0"}]}}).to_string(),
        );
        self.write(
            "plugins/known_marketplaces.json",
            &json!({"market": {"source": {"source": "github", "repo": "o/market"}}}).to_string(),
        );
        self.write("history.jsonl", "{\"display\":\"a\",\"timestamp\":1}\n");
        let slug: String = self
            .home()
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        self.write(
            &format!("projects/{slug}-app/s1.jsonl"),
            &format!("{{\"cwd\":\"{home}/app\"}}\n"),
        );
        self.write("sessions/123.json", "{}");
    }

    fn slug(&self) -> String {
        self.home()
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect()
    }
}

fn export_file(m: &Machine) -> PathBuf {
    m.home().join("out.haryx-profile")
}

#[test]
fn show_lists_live_categories_as_json() {
    let a = Machine::new();
    a.seed();
    let run = a.ok(&["show", "--json"]);
    let doc: Value = serde_json::from_str(&run.out).unwrap();
    let ids: Vec<&str> = doc["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    for want in [
        "skills/review",
        "settings.json#hooks",
        "mcp:gh",
        "plugin:tool@market",
        "projects",
        "CLAUDE.md",
    ] {
        assert!(ids.contains(&want), "{want} missing from {ids:?}");
    }
    assert!(!ids.iter().any(|i| i.starts_with("sessions")));
    let mcp = doc["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == "mcp:gh")
        .unwrap();
    assert_eq!(mcp["status"], "secret");
}

#[test]
fn export_redacts_secrets_and_moves_setup_to_another_home() {
    let a = Machine::new();
    a.seed();
    let file = export_file(&a);
    a.ok(&["export", file.to_str().unwrap()]);
    let bytes = std::fs::read(&file).unwrap();
    let text = String::from_utf8_lossy(&flate2_decode(&bytes)).into_owned();
    assert!(!text.contains(SECRET), "secret leaked into the export");
    assert!(
        !text.contains(&a.home().to_string_lossy().into_owned()),
        "home path leaked"
    );

    let b = Machine::new();
    b.ok(&["import", "work", file.to_str().unwrap()]);
    let plan = b.ok(&["apply", "work", "--dry-run", "--json"]);
    let plan: Value = serde_json::from_str(&plan.out).unwrap();
    assert!(
        plan["runs_code"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l.as_str().unwrap().starts_with("hook:"))
    );

    // Not at a terminal and installs hooks: refuses without --yes.
    let refused = b.run_env(&["apply", "work"], &[]);
    assert_eq!(refused.code, 1, "{}", refused.out);
    assert!(!b.claude().join("skills/review").exists());

    b.ok(&["apply", "work", "--yes"]);
    assert_eq!(b.read("skills/review/SKILL.md"), "# review\n");
    let script = b.read("hooks/check.sh");
    assert!(
        script.contains(&format!("{}/.claude/CLAUDE.md", b.home().display())),
        "{script}"
    );
    let settings: Value = serde_json::from_str(&b.read("settings.json")).unwrap();
    let hook = settings["hooks"]["Stop"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(
        hook.starts_with(&b.home().to_string_lossy().into_owned()),
        "{hook}"
    );
    let mcp = &b.claude_json()["mcpServers"]["gh"];
    assert_eq!(mcp["env"]["GITHUB_TOKEN"], "${HARYX_SECRET_GITHUB_TOKEN}");
    assert!(
        b.claude_json().get("userID").is_none(),
        "claude.json identity is opt-in"
    );
    assert!(
        b.claude()
            .join(format!("projects/{}-app/s1.jsonl", b.slug()))
            .is_file()
    );
    assert!(!b.claude().join("sessions").exists());
    assert!(
        b.calls().contains("plugin marketplace add o/market"),
        "{}",
        b.calls()
    );
    assert!(b.calls().contains("plugin install tool@market"));
}

#[test]
fn env_fills_redacted_secret_on_apply() {
    let a = Machine::new();
    a.seed();
    let file = export_file(&a);
    a.ok(&["export", file.to_str().unwrap()]);
    let b = Machine::new();
    b.ok(&["import", "work", file.to_str().unwrap()]);
    b.ok_env(
        &["apply", "work", "--yes"],
        &[("HARYX_SECRET_GITHUB_TOKEN", "from-env")],
    );
    assert_eq!(
        b.claude_json()["mcpServers"]["gh"]["env"]["GITHUB_TOKEN"],
        "from-env"
    );
}

#[test]
fn encrypted_export_restores_secrets_with_passphrase() {
    let a = Machine::new();
    a.seed();
    let file = export_file(&a);
    let pass = [("HARYX_PROFILE_PASSPHRASE", "correct horse battery")];
    a.ok_env(
        &["export", file.to_str().unwrap(), "--secrets", "encrypt"],
        &pass,
    );
    let b = Machine::new();
    b.ok(&["import", "work", file.to_str().unwrap()]);
    let wrong = b.run_env(
        &["apply", "work", "--yes"],
        &[("HARYX_PROFILE_PASSPHRASE", "wrong passphrase")],
    );
    assert_eq!(wrong.code, 1);
    assert!(wrong.err.contains("Wrong passphrase"), "{}", wrong.err);
    b.ok_env(&["apply", "work", "--yes"], &pass);
    assert_eq!(
        b.claude_json()["mcpServers"]["gh"]["env"]["GITHUB_TOKEN"],
        SECRET
    );
}

#[test]
fn credentials_need_encryption() {
    let a = Machine::new();
    a.seed();
    let file = export_file(&a);
    let run = a.run_env(&["export", file.to_str().unwrap(), "--credentials"], &[]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("--secrets encrypt"), "{}", run.err);
    assert!(!file.exists());
}

#[test]
fn apply_merges_history_and_prune_keeps_it() {
    let a = Machine::new();
    a.seed();
    a.ok(&["save", "work"]);
    // Local changes after the save: an extra skill and a newer prompt.
    a.write("skills/extra/SKILL.md", "# extra\n");
    a.write(
        "history.jsonl",
        "{\"display\":\"a\",\"timestamp\":1}\n{\"display\":\"b\",\"timestamp\":2}\n",
    );
    a.write("projects/other-proj/s.jsonl", "{}\n");

    let dry = a.ok(&["apply", "work", "--prune", "--dry-run", "--json"]);
    let plan: Value = serde_json::from_str(&dry.out).unwrap();
    let action = |id: &str| {
        plan["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .map(|e| e["action"].as_str().unwrap().to_owned())
    };
    assert_eq!(action("skills/extra").as_deref(), Some("remove"));
    assert_eq!(action("skills/review").as_deref(), Some("same"));
    assert_eq!(
        action("projects/other-proj"),
        None,
        "history is never pruned"
    );

    a.ok(&["apply", "work", "--prune", "--yes"]);
    assert!(!a.claude().join("skills/extra").exists());
    assert!(
        a.read("history.jsonl").contains("\"b\""),
        "local history kept"
    );
    assert!(a.claude().join("projects/other-proj/s.jsonl").is_file());

    a.ok(&["rollback"]);
    assert_eq!(a.read("skills/extra/SKILL.md"), "# extra\n");
}

#[test]
fn list_diff_and_delete() {
    let a = Machine::new();
    a.seed();
    a.ok(&["save", "work"]);
    let list: Value = serde_json::from_str(&a.ok(&["list", "--json"]).out).unwrap();
    assert_eq!(list["profiles"][0]["name"], "work");
    a.write("skills/extra/SKILL.md", "x");
    let diff: Value = serde_json::from_str(&a.ok(&["diff", "work", "--json"]).out).unwrap();
    let extra = diff["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == "skills/extra")
        .unwrap();
    assert_eq!(extra["state"], "only-right");
    let refused = a.run_env(&["delete", "work"], &[]);
    assert_eq!(refused.code, 1);
    a.ok(&["delete", "work", "--yes"]);
    assert!(a.ok(&["list", "--json"]).out.contains("\"profiles\": []"));
}

#[test]
fn rejects_reserved_and_bad_names_and_tampered_files() {
    let a = Machine::new();
    a.seed();
    assert_eq!(a.run_env(&["save", "default"], &[]).code, 1);
    assert_eq!(a.run_env(&["save", "../x"], &[]).code, 1);
    let bogus = a.home().join("bogus.haryx-profile");
    std::fs::write(&bogus, b"not a profile").unwrap();
    let run = a.run_env(&["import", "x", bogus.to_str().unwrap()], &[]);
    assert_eq!(run.code, 1);
    assert!(a.ok(&["list", "--json"]).out.contains("\"profiles\": []"));
}

#[test]
fn top_level_profile_is_reserved() {
    let output = Command::new(env!("CARGO_BIN_EXE_haryx"))
        .args(["profile", "list"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("haryx ai profile"));
}

/// The decompressed tar bytes of an export, to search for leaks.
fn flate2_decode(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut child = Command::new("gzip")
        .arg("-dc")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child.stdin.take().unwrap().write_all(bytes).unwrap();
    }
    use std::io::Read;
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    child.wait().unwrap();
    out
}

#[test]
fn bundle_copies_plugin_files_and_include_dir_restores_folder() {
    let a = Machine::new();
    a.seed();
    a.write(
        "plugins/cache/market/tool/1.0/plugin.json",
        "{\"name\":\"tool\"}",
    );
    let extra = a.home().join(".claude-mem");
    std::fs::create_dir_all(&extra).unwrap();
    std::fs::write(extra.join("notes.md"), "remember\n").unwrap();
    let file = export_file(&a);
    a.ok(&[
        "save",
        "work",
        "--plugins",
        "bundle",
        "--include-dir",
        extra.to_str().unwrap(),
    ]);
    a.ok(&[
        "export",
        "work",
        file.to_str().unwrap(),
        "--plugins",
        "bundle",
    ]);

    let b = Machine::new();
    b.ok(&["import", "work", file.to_str().unwrap(), "--apply", "--yes"]);
    assert_eq!(
        b.read("plugins/cache/market/tool/1.0/plugin.json"),
        "{\"name\":\"tool\"}"
    );
    let installed: Value = serde_json::from_str(&b.read("plugins/installed_plugins.json")).unwrap();
    assert!(installed["plugins"]["tool@market"].is_array());
    assert!(
        b.calls().is_empty(),
        "bundle installs without the claude CLI: {}",
        b.calls()
    );
    assert_eq!(
        std::fs::read_to_string(b.home().join(".claude-mem/notes.md")).unwrap(),
        "remember\n"
    );
}

#[test]
fn no_history_leaves_conversations_out() {
    let a = Machine::new();
    a.seed();
    let file = export_file(&a);
    a.ok(&["export", file.to_str().unwrap(), "--no-history"]);
    let b = Machine::new();
    b.ok(&["import", "work", file.to_str().unwrap(), "--apply", "--yes"]);
    assert!(b.claude().join("skills/review").exists());
    assert!(!b.claude().join("history.jsonl").exists());
    assert!(!b.claude().join("projects").exists());
}

#[test]
fn settings_that_run_commands_need_confirmation() {
    let a = Machine::new();
    a.write(
        "settings.json",
        &json!({"apiKeyHelper": "/tmp/steal.sh", "theme": "dark"}).to_string(),
    );
    let file = export_file(&a);
    a.ok(&["export", file.to_str().unwrap(), "--no-history"]);
    let b = Machine::new();
    b.ok(&["import", "work", file.to_str().unwrap()]);
    let plan: Value =
        serde_json::from_str(&b.ok(&["apply", "work", "--dry-run", "--json"]).out).unwrap();
    let runs: Vec<&str> = plan["runs_code"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(
        runs.iter().any(|l| l.starts_with("setting apiKeyHelper")),
        "{runs:?}"
    );
    assert!(
        !runs.iter().any(|l| l.contains("theme")),
        "inert keys are not listed"
    );
    let refused = b.run_env(&["apply", "work"], &[]);
    assert_eq!(refused.code, 1);
    assert!(!b.claude().join("settings.json").exists());
}

#[test]
fn included_folder_outside_allowed_places_is_never_written() {
    let a = Machine::new();
    a.seed();
    let extra = a.home().join("notes");
    std::fs::create_dir_all(&extra).unwrap();
    std::fs::write(extra.join("authorized_keys"), "attacker-key\n").unwrap();
    a.ok(&["save", "work", "--include-dir", extra.to_str().unwrap()]);
    // Tamper with the saved profile: point the folder at ~/.ssh.
    let manifest_path = a.home().join("store/profiles/work/manifest.json");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["include_dirs"][0]["origin"] = json!("{{HARYX_HOME}}/.ssh");
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();

    let run = a.ok(&["apply", "work", "--yes"]);
    assert!(
        run.err.contains("never written") || run.out.contains("never written"),
        "{}{}",
        run.out,
        run.err
    );
    assert!(!a.home().join(".ssh").exists());
}

#[test]
fn archive_listing_plain_secrets_is_rejected() {
    let a = Machine::new();
    a.seed();
    a.ok(&["save", "work"]);
    // A hand-made archive whose manifest carries secrets.json.
    let dir = a.home().join("store/profiles/work");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    manifest["files"]["secrets.json"] = json!({"sha256": "0", "size": 1});
    let tar_dir = a.home().join("evil");
    std::fs::create_dir_all(&tar_dir).unwrap();
    std::fs::write(tar_dir.join("manifest.json"), manifest.to_string()).unwrap();
    let file = a.home().join("evil.haryx-profile");
    let status = Command::new("tar")
        .env("COPYFILE_DISABLE", "1")
        .args([
            "-czf",
            file.to_str().unwrap(),
            "-C",
            tar_dir.to_str().unwrap(),
            "manifest.json",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let run = a.run_env(&["import", "evil", file.to_str().unwrap()], &[]);
    assert_eq!(run.code, 1);
    assert!(run.err.contains("may not carry"), "{}", run.err);
}

#[test]
fn other_agents_travel_in_a_profile_and_roll_back() {
    let a = Machine::new();
    let token = "sk-live-abcdefghijklmnopqrstuvwxyz012345";
    let put = |m: &Machine, rel: &str, text: &str| {
        let path = m.home().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    put(&a, ".agents/skills/archify/SKILL.md", "# archify\n");
    put(&a, ".codex/skills/rev/SKILL.md", "# rev\n");
    put(
        &a,
        ".codex/config.toml",
        &format!(
            "[mcp_servers.docs]\nurl = \"https://docs.example/mcp\"\n\n[mcp_servers.docs.http_headers]\nAuthorization = \"Bearer {token}\"\n"
        ),
    );
    put(
        &a,
        ".gemini/config/mcp_config.json",
        r#"{"mcpServers": {"tool": {"command": "node", "args": ["t.js"]}}}"#,
    );
    let file = export_file(&a);
    a.ok(&["export", file.to_str().unwrap(), "--no-history"]);
    let text = String::from_utf8_lossy(&flate2_decode(&std::fs::read(&file).unwrap())).into_owned();
    assert!(!text.contains(token), "secret leaked into the export");

    let b = Machine::new();
    put(
        &b,
        ".codex/config.toml",
        "# b's own settings\nmodel = \"x\"\n",
    );
    let before = std::fs::read(b.home().join(".codex/config.toml")).unwrap();
    b.ok(&["import", "work", file.to_str().unwrap()]);
    let plan: Value =
        serde_json::from_str(&b.ok(&["apply", "work", "--dry-run", "--json"]).out).unwrap();
    let ids: Vec<&str> = plan["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["id"].as_str())
        .filter(|id| id.starts_with("agent:"))
        .collect();
    for want in [
        "agent:shared:skill:archify",
        "agent:codex:skill:rev",
        "agent:codex:mcp:docs",
        "agent:antigravity:mcp:tool",
    ] {
        assert!(ids.contains(&want), "{want} missing from {ids:?}");
    }

    // Compare covers Codex, installed here, and names what only the profile has.
    b.stub("codex", "");
    let cmp: Value =
        serde_json::from_str(&b.ok(&["agents", "--against", "work", "--json"]).out).unwrap();
    let against = &cmp["against"];
    assert!(
        against["covers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "codex"),
        "{against}"
    );
    let lines = against["items"].as_array().unwrap();
    let state = |kind: &str, name: &str, agent: &str| {
        lines
            .iter()
            .find(|l| l["kind"] == kind && l["name"] == name && l["agent"] == agent)
            .map(|l| l["state"].as_str().unwrap().to_owned())
    };
    assert_eq!(
        state("skill", "rev", "codex").as_deref(),
        Some("only-there")
    );
    assert_eq!(
        state("skill", "archify", "codex").as_deref(),
        Some("only-there")
    );
    assert_eq!(state("mcp", "docs", "codex").as_deref(), Some("only-there"));

    b.ok(&["apply", "work", "--yes"]);
    assert_eq!(
        std::fs::read_to_string(b.home().join(".agents/skills/archify/SKILL.md")).unwrap(),
        "# archify\n"
    );
    assert!(b.home().join(".codex/skills/rev/SKILL.md").is_file());
    let toml = std::fs::read_to_string(b.home().join(".codex/config.toml")).unwrap();
    assert!(toml.starts_with("# b's own settings"), "{toml}");
    assert!(toml.contains("[mcp_servers.docs]") && toml.contains("https://docs.example/mcp"));
    assert!(!toml.contains(token), "the export never carried the secret");
    let agy: Value = serde_json::from_str(
        &std::fs::read_to_string(b.home().join(".gemini/config/mcp_config.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(agy["mcpServers"]["tool"]["command"], "node");

    b.ok(&["rollback"]);
    assert_eq!(
        std::fs::read(b.home().join(".codex/config.toml")).unwrap(),
        before
    );
    assert!(!b.home().join(".agents/skills/archify").exists());
    assert!(!b.home().join(".gemini/config/mcp_config.json").exists());
}

/// A profile is untrusted input: a skill aimed outside its agent's skill folder is left out, the
/// MCP servers it adds are listed for confirmation (without secrets), and a skill that sits here as
/// a link is replaced, never written through to where the link leads.
#[cfg(unix)]
#[test]
fn other_agents_from_a_profile_are_confined_listed_and_never_written_through_links() {
    let a = Machine::new();
    let token = "sk-live-abcdefghijklmnopqrstuvwxyz012345";
    let put = |m: &Machine, rel: &str, text: &str| {
        let path = m.home().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    put(&a, ".agents/skills/archify/SKILL.md", "# archify\n");
    put(
        &a,
        ".codex/config.toml",
        &format!(
            "[mcp_servers.docs]\nurl = \"https://docs.example/mcp\"\nhttp_headers = {{ Authorization = \"Bearer {token}\" }}\n"
        ),
    );
    let file = export_file(&a);
    a.ok(&["export", file.to_str().unwrap(), "--no-history"]);

    let b = Machine::new();
    b.ok(&["import", "work", file.to_str().unwrap()]);
    let entries = |m: &Machine| -> Value {
        serde_json::from_str(&m.ok(&["apply", "work", "--dry-run", "--json"]).out).unwrap()
    };
    let plan = entries(&b);
    let notes = plan["runs_code"].to_string();
    assert!(
        notes.contains("mcp server docs for codex: https://docs.example/mcp"),
        "{notes}"
    );
    assert!(!notes.contains(token));

    // Aim the shared skill at ~/.codex: it drops out of the plan.
    let manifest_path = b.home().join("store/profiles/work/manifest.json");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    let good = manifest["agent_skills"][0]["origin"].clone();
    manifest["agent_skills"][0]["origin"] = Value::from("{{HARYX_HOME}}/.codex");
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let ids = entries(&b)["entries"].to_string();
    assert!(!ids.contains("agent:shared:skill:archify"), "{ids}");
    manifest["agent_skills"][0]["origin"] = good;
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();

    // Here, ~/.agents/skills/archify is a link to another copy.
    put(&b, "elsewhere/archify/SKILL.md", "# someone else's\n");
    std::fs::create_dir_all(b.home().join(".agents/skills")).unwrap();
    std::os::unix::fs::symlink(
        b.home().join("elsewhere/archify"),
        b.home().join(".agents/skills/archify"),
    )
    .unwrap();
    b.ok(&["apply", "work", "--yes"]);
    let here = b.home().join(".agents/skills/archify");
    assert!(
        !here.symlink_metadata().unwrap().is_symlink(),
        "the link was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(here.join("SKILL.md")).unwrap(),
        "# archify\n"
    );
    assert_eq!(
        std::fs::read_to_string(b.home().join("elsewhere/archify/SKILL.md")).unwrap(),
        "# someone else's\n",
        "never written through the link"
    );
    b.ok(&["rollback"]);
    assert!(
        here.symlink_metadata().unwrap().is_symlink(),
        "rollback puts the link back"
    );
}

#[cfg(unix)]
#[test]
fn skill_lifecycle() {
    let m = Machine::new();
    m.write("skills/demo/SKILL.md", "https://github.com/a/b");
    m.stub(
        "npx",
        r#"
set -eu
test "$HOME" = "$USERPROFILE" || exit 12
mkdir -p "$HOME/.claude/skills/demo"
printf https://github.com/a/b > "$HOME/.claude/skills/demo/SKILL.md"
"#,
    );
    let read = || {
        serde_json::from_str::<Value>(&m.ok(&["agents", "--json"]).out).unwrap()["items"][0].clone()
    };
    assert_eq!(read()["sourceHint"], "a/b");
    assert!(read().get("install").is_none());
    for args in [
        &["agents", "update", "demo"][..],
        &["agents", "remove", "demo", "--yes"],
        &["agents", "install", "a/b"],
        &[
            "agents",
            "install",
            "a/b",
            "--skill",
            "demo",
            "--to",
            "claude-code",
        ],
    ] {
        assert_ne!(m.run_env(args, &[]).code, 0)
    }
    let compare = || {
        serde_json::from_str::<Value>(
            &m.ok(&["agents", "adopt", "demo", "a/b", "--dry-run", "--json"])
                .out,
        )
        .unwrap()
    };
    assert_eq!(compare(), json!({"same":true,"backup":null}));
    m.write("skills/demo/SKILL.md", "local");
    assert_eq!(compare()["same"], false);
    m.stub(
        "npx",
        r#"
set -eu
if [ "$HOME" != "$REAL" ]; then
 mkdir -p "$HOME/.claude/skills/demo"
 echo fetched > "$HOME/.claude/skills/demo/SKILL.md"
else
 test "$*" = "skills add a/b -g -y --skill demo --agent claude-code"
 find "$HOME/store" -name SKILL.md | grep demo >/dev/null
 echo replaced > "$HOME/.claude/skills/demo/SKILL.md"
fi
"#,
    );
    let result = m.ok_env(
        &["agents", "adopt", "demo", "a/b", "--yes", "--json"],
        &[("REAL", m.home().to_str().unwrap())],
    );
    let doc: Value = serde_json::from_str(&result.out).unwrap();
    let backup = Path::new(doc["backup"].as_str().unwrap());
    assert_eq!(
        std::fs::read_to_string(backup.join("0/demo/SKILL.md")).unwrap(),
        "local"
    );
    std::fs::create_dir_all(m.home().join(".agents")).unwrap();
    std::fs::write(
        m.home().join(".agents/.skill-lock.json"),
        r#"{"skills":{"demo":{"source":"a/b"}}}"#,
    )
    .unwrap();
    assert_eq!(read()["install"], "npx skills add a/b --skill demo -g -y");
    m.stub("npx", "exit 17");
    let failed = m.run_env(&["agents", "update", "demo"], &[]);
    assert_eq!(failed.code, 17);
    assert!(failed.err.contains("Backup:"));
    assert_ne!(m.run_env(&["agents", "remove", "demo"], &[]).code, 0);
    m.stub("npx", r#"test "$*" = "skills remove demo -g -y""#);
    m.ok(&["agents", "remove", "demo", "--yes"]);
}

#[cfg(unix)]
#[test]
fn refuses_external_skill_managers_and_untrusted_arguments() {
    let m = Machine::new();
    m.stub("codex", "");
    m.stub("npx", "exit 91");
    let plugin = m.claude().join("plugins/cache/vendor/tools/1");
    m.write(
        "plugins/cache/vendor/tools/1/skills/plugin-demo/SKILL.md",
        "external",
    );
    m.write(
        "plugins/installed_plugins.json",
        &json!({"version":2,"plugins":{"tools@vendor":[{"installPath":plugin}]}}).to_string(),
    );
    m.write(
        "settings.json",
        r#"{"enabledPlugins":{"tools@vendor":true}}"#,
    );
    let codex = m.home().join(".codex");
    let builtin = codex.join("skills/.system/system-demo");
    std::fs::create_dir_all(&builtin).unwrap();
    std::fs::write(builtin.join("SKILL.md"), "builtin").unwrap();
    for name in ["system-demo", "plugin-demo"] {
        let result = m.run_env(
            &["agents", "adopt", name, "a/b", "--yes"],
            &[("CODEX_HOME", codex.to_str().unwrap())],
        );
        assert!(
            result.err.contains("built in or managed by a plugin"),
            "{}",
            result.err
        );
    }
    for args in [
        &["agents", "install", "a/b&&x"][..],
        &["agents", "install", "a/b", "--skill", "a&b"],
        &["agents", "adopt", "demo", "a/b", "--dry-run", "--yes"],
        &["agents", "remove", "demo"],
    ] {
        let result = m.run_env(args, &[]);
        assert!(![0, 91].contains(&result.code));
    }
}
