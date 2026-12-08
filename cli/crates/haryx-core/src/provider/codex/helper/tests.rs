use super::*;

fn no_sessions_asked() -> Vec<String> {
    panic!("listed sessions for a current server")
}

fn never() -> Result<(), String> {
    panic!("restarted when it should not have")
}

#[test]
fn a_server_started_after_the_last_switch_is_left_alone() {
    for (started, switched) in [
        (Some(200), Some(100)),
        (Some(100), Some(100)),
        (Some(100), None),
        (None, Some(100)),
    ] {
        assert_eq!(
            settle_with(started, switched, no_sessions_asked, never),
            Settle::Current
        );
    }
}

#[test]
fn a_stale_server_restarts_only_when_no_session_needs_it() {
    let mut restarted = false;
    let done = settle_with(Some(100), Some(200), Vec::new, || {
        restarted = true;
        Ok(())
    });
    assert!(restarted);
    assert_eq!(done, Settle::Restarted);

    let held = settle_with(Some(100), Some(200), || vec!["codex".into()], never);
    assert_eq!(held, Settle::Waiting(vec!["codex".into()]));
    assert_eq!(held.name(), Some("waiting"));
    assert_eq!(held.sessions(), ["codex".to_string()]);

    let failed = settle_with(Some(100), Some(200), Vec::new, || Err("no".into()));
    assert_eq!(failed, Settle::Failed("no".into()));
}

#[test]
fn the_server_and_its_updater_are_not_sessions_and_editors_never_hold_a_restart() {
    let daemon = "/Users/a/.codex/packages/app-server-daemon/releases/0.174.0/bin/codex app-server \
                  --listen unix:// --managed-daemon";
    assert_eq!(classify(daemon), None);
    assert_eq!(
        classify("/x/bin/codex app-server daemon pid-update-loop"),
        None
    );
    let editor = "codex app-server --analytics-default-enabled";
    assert_eq!(classify(editor), Some(("codex".into(), false)));
    assert_eq!(
        classify("codex --no-daemon resume 019a"),
        Some(("codex".into(), false))
    );
    assert_eq!(classify("codex"), Some(("codex".into(), true)));
    assert_eq!(
        classify("/opt/homebrew/bin/codex resume"),
        Some(("codex".into(), true))
    );
    assert_eq!(
        classify("/Applications/Codex.app/Contents/MacOS/Codex"),
        Some(("Codex app".into(), true))
    );
    assert_eq!(classify("node /usr/lib/server.js"), None);
    assert_eq!(classify(""), None);

    let running = Running::from_args([daemon, editor, "codex", "vim"]);
    assert_eq!(running.holding, ["codex", "codex"]);
    assert_eq!(running.on_server, ["codex"]);
}

#[test]
fn the_server_start_time_comes_from_its_pid_file_while_it_runs() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(started_at(dir.path()), None);
    let pids = dir.path().join("app-server-daemon");
    std::fs::create_dir_all(&pids).unwrap();
    let me = std::process::id();
    std::fs::write(
        pids.join("daemon.pid"),
        format!(r#"{{"pid":{me},"processIdentity":{{"startSeconds":1796721841}}}}"#),
    )
    .unwrap();
    assert_eq!(started_at(dir.path()), Some(1796721841));
    std::fs::write(pids.join("daemon.pid"), format!(r#"{{"pid":{me}}}"#)).unwrap();
    assert_eq!(started_at(dir.path()), Some(0));
    std::fs::write(pids.join("daemon.pid"), "not json").unwrap();
    assert_eq!(started_at(dir.path()), None);
}

#[test]
fn the_message_names_the_old_account_and_how_to_restart_now() {
    assert_eq!(message(&Settle::Current, "a@x.com"), None);
    let waiting = message(&Settle::Waiting(vec!["codex".into()]), "a@x.com").unwrap();
    assert!(waiting.starts_with("codex running:"), "{waiting}");
    assert!(
        waiting.contains("a@x.com") && waiting.contains("restart-server"),
        "{waiting}"
    );
    let failed = message(&Settle::Failed("boom".into()), "a@x.com").unwrap();
    assert!(failed.contains("boom") && failed.contains("codex app-server daemon restart"));
}
