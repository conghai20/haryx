use std::cell::RefCell;

use super::*;

fn account(num: &str, email: &str, headroom: Option<f64>) -> TokenAccount {
    TokenAccount {
        num: num.into(),
        email: email.into(),
        token: format!("sk-ant-oat01-{num}"),
        is_api_key: false,
        disabled: false,
        groups: Vec::new(),
        headroom,
        threshold: 90.0,
    }
}

fn target(account: Option<&str>) -> Target {
    Target {
        forge: Forge::Github,
        repo: "acme/api".into(),
        environment: None,
        secret: OAUTH_SECRET.into(),
        account: account.map(str::to_owned),
        group: None,
        added: "2026-12-22T00:00:00Z".into(),
        pushed: None,
        last_error: None,
    }
}

fn pushed(email: &str, token: &str) -> Option<Pushed> {
    Some(Pushed {
        email: email.into(),
        fingerprint: fingerprint(token),
        at: "2026-12-22T00:00:00Z".into(),
    })
}

fn candidate(email: &str, headroom: Option<f64>) -> Candidate {
    Candidate {
        email: email.into(),
        headroom,
        floor: 10.0,
    }
}

#[test]
fn choose_takes_most_headroom() {
    let c = [candidate("a", Some(30.0)), candidate("b", Some(70.0))];
    assert_eq!(choose(&c, None).unwrap().email, "b");
}

#[test]
fn choose_keeps_current_while_it_is_under_its_threshold() {
    let c = [candidate("a", Some(30.0)), candidate("b", Some(70.0))];
    assert_eq!(choose(&c, Some("A")).unwrap().email, "a");
}

#[test]
fn choose_leaves_a_used_up_current_account() {
    let c = [candidate("a", Some(5.0)), candidate("b", Some(40.0))];
    assert_eq!(choose(&c, Some("a")).unwrap().email, "b");
}

#[test]
fn choose_prefers_unread_over_used_up_and_still_answers_when_all_are_used_up() {
    let c = [candidate("a", Some(2.0)), candidate("b", None)];
    assert_eq!(choose(&c, None).unwrap().email, "b");
    let used = [candidate("a", Some(2.0)), candidate("b", Some(8.0))];
    assert_eq!(choose(&used, None).unwrap().email, "b");
    assert!(choose(&[], None).is_none());
}

#[test]
fn plan_pushes_a_new_target_and_keeps_an_up_to_date_one() {
    let accounts = [account("1", "a@x", Some(50.0))];
    let fresh = target(None);
    assert!(
        matches!(plan_target(&fresh, &accounts), Action::Push { ref email, .. } if email == "a@x")
    );
    let done = Target {
        pushed: pushed("a@x", &accounts[0].token),
        ..fresh
    };
    assert_eq!(
        plan_target(&done, &accounts),
        Action::Keep {
            email: "a@x".into()
        }
    );
}

#[test]
fn plan_pushes_again_when_the_token_changed() {
    let accounts = [account("1", "a@x", Some(50.0))];
    let stale = Target {
        pushed: pushed("a@x", "sk-ant-oat01-old"),
        ..target(None)
    };
    assert!(matches!(
        plan_target(&stale, &accounts),
        Action::Push { .. }
    ));
}

#[test]
fn plan_follows_the_best_account_and_skips_api_keys_disabled_and_other_groups() {
    let mut key = account("1", "key@x", Some(99.0));
    key.is_api_key = true;
    let mut off = account("2", "off@x", Some(98.0));
    off.disabled = true;
    let mut other = account("3", "other@x", Some(97.0));
    other.groups = vec!["home".into()];
    let mut work = account("4", "work@x", Some(20.0));
    work.groups = vec!["Work".into()];
    let accounts = [key, off, other, work];
    let grouped = Target {
        group: Some("work".into()),
        ..target(None)
    };
    assert!(
        matches!(plan_target(&grouped, &accounts), Action::Push { ref email, .. } if email == "work@x")
    );
    assert!(
        matches!(plan_target(&target(None), &accounts), Action::Push { ref email, .. } if email == "other@x")
    );
}

#[test]
fn plan_fails_without_a_usable_account() {
    let accounts = [account("1", "a@x", Some(50.0))];
    assert!(matches!(
        plan_target(&target(Some("zz@x")), &accounts),
        Action::Fail(_)
    ));
    let grouped = Target {
        group: Some("none".into()),
        ..target(None)
    };
    assert!(matches!(plan_target(&grouped, &accounts), Action::Fail(ref w) if w.contains("none")));
}

#[test]
fn plan_pins_an_api_key_account() {
    let mut key = account("1", "key@x", None);
    key.is_api_key = true;
    key.token = "sk-ant-api03-k".into();
    let pinned = Target {
        secret: API_KEY_SECRET.into(),
        ..target(Some("KEY@x"))
    };
    assert!(
        matches!(plan_target(&pinned, &[key]), Action::Push { ref token, .. } if token == "sk-ant-api03-k")
    );
}

fn seeded_store(targets: Vec<Target>) -> (tempfile::TempDir, CiStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = CiStore::new(dir.path());
    store.update(|_| Ok((targets, ()))).unwrap();
    (dir, store)
}

#[test]
fn sync_pushes_once_then_leaves_the_secret_alone() {
    let (_dir, store) = seeded_store(vec![target(None)]);
    let accounts = [account("1", "a@x", Some(50.0))];
    let calls = RefCell::new(Vec::new());
    let push = |t: &Target, token: &str| {
        calls.borrow_mut().push((t.id(), token.to_owned()));
        Ok(())
    };
    let first = sync(&store, &|| Ok(accounts.to_vec()), &push, None, false, false).unwrap();
    assert_eq!(first[0].result, "pushed");
    let second = sync(&store, &|| Ok(accounts.to_vec()), &push, None, false, false).unwrap();
    assert_eq!(second[0].result, "unchanged");
    assert_eq!(calls.borrow().len(), 1);
    assert_eq!(
        calls.borrow()[0],
        (
            "acme/api:CLAUDE_CODE_OAUTH_TOKEN".into(),
            accounts[0].token.clone()
        )
    );
    let saved = &store.load().unwrap()[0];
    assert_eq!(saved.pushed.as_ref().unwrap().email, "a@x");
    let text = std::fs::read_to_string(_dir.path().join(STATE_FILE)).unwrap();
    assert!(
        !text.contains(&accounts[0].token),
        "ci.json must never hold a token"
    );
}

#[test]
fn sync_rotates_when_the_carried_account_is_used_up_and_reports_the_previous_one() {
    let accounts = [
        account("1", "a@x", Some(5.0)),
        account("2", "b@x", Some(60.0)),
    ];
    let (_dir, store) = seeded_store(vec![Target {
        pushed: pushed("a@x", &accounts[0].token),
        ..target(None)
    }]);
    let out = sync(
        &store,
        &|| Ok(accounts.to_vec()),
        &|_, _| Ok(()),
        None,
        false,
        false,
    )
    .unwrap();
    assert_eq!(out[0].account.as_deref(), Some("b@x"));
    assert_eq!(out[0].previous.as_deref(), Some("a@x"));
}

#[test]
fn sync_records_a_failed_push_and_clears_it_on_the_next_good_one() {
    let (_dir, store) = seeded_store(vec![target(None)]);
    let accounts = [account("1", "a@x", Some(50.0))];
    let out = sync(
        &store,
        &|| Ok(accounts.to_vec()),
        &|_, _| Err("no access".into()),
        None,
        false,
        false,
    )
    .unwrap();
    assert_eq!(out[0].result, "failed");
    assert_eq!(
        store.load().unwrap()[0].last_error.as_deref(),
        Some("no access")
    );
    assert!(store.load().unwrap()[0].pushed.is_none());
    sync(
        &store,
        &|| Ok(accounts.to_vec()),
        &|_, _| Ok(()),
        None,
        false,
        false,
    )
    .unwrap();
    assert!(store.load().unwrap()[0].last_error.is_none());
}

#[test]
fn sync_dry_run_and_only_change_nothing_else() {
    let other = Target {
        forge: Forge::Github,
        repo: "acme/web".into(),
        ..target(None)
    };
    let (_dir, store) = seeded_store(vec![target(None), other]);
    let accounts = [account("1", "a@x", Some(50.0))];
    let never = |_: &Target, _: &str| -> std::result::Result<(), String> { panic!("pushed") };
    let dry = sync(&store, &|| Ok(accounts.to_vec()), &never, None, false, true).unwrap();
    assert!(dry.iter().all(|o| o.result == "would-push"));
    let one = sync(
        &store,
        &|| Ok(accounts.to_vec()),
        &|_, _| Ok(()),
        Some("ACME/WEB:claude_code_oauth_token"),
        false,
        false,
    )
    .unwrap();
    assert_eq!(one.len(), 1);
    let saved = store.load().unwrap();
    assert!(saved[0].pushed.is_none());
    assert!(saved[1].pushed.is_some());
}

#[test]
fn sync_force_pushes_an_up_to_date_target() {
    let accounts = [account("1", "a@x", Some(50.0))];
    let (_dir, store) = seeded_store(vec![Target {
        pushed: pushed("a@x", &accounts[0].token),
        ..target(None)
    }]);
    let out = sync(
        &store,
        &|| Ok(accounts.to_vec()),
        &|_, _| Ok(()),
        None,
        true,
        false,
    )
    .unwrap();
    assert_eq!(out[0].result, "pushed");
    assert!(out[0].previous.is_none());
}

#[test]
fn repo_names_are_normalized_and_bad_ones_refused() {
    for good in [
        "acme/api",
        " https://github.com/acme/api.git ",
        "github.com/acme/api/",
        "git@github.com:acme/api.git",
    ] {
        assert_eq!(
            Forge::Github.normalize_repo(good).unwrap(),
            "acme/api",
            "{good}"
        );
    }
    for bad in [
        "acme",
        "acme/",
        "/api",
        "acme/api/x",
        "-x/api",
        "ac me/api",
        "acme/..",
        "a/b;rm",
    ] {
        assert!(Forge::Github.normalize_repo(bad).is_err(), "{bad}");
    }
}

#[test]
fn secret_and_environment_names_follow_github_rules() {
    assert_eq!(
        Forge::Github
            .normalize_secret_name(" claude_code_oauth_token")
            .unwrap(),
        OAUTH_SECRET
    );
    for bad in ["", "1ABC", "GITHUB_TOKEN", "A-B", "A B"] {
        assert!(Forge::Github.normalize_secret_name(bad).is_err(), "{bad}");
    }
    assert_eq!(
        Forge::Github.normalize_environment(" production ").unwrap(),
        "production"
    );
    for bad in ["", "-x", "a;b", "a/b"] {
        assert!(Forge::Github.normalize_environment(bad).is_err(), "{bad}");
    }
}

#[test]
fn target_ids_include_the_environment() {
    let env = Target {
        environment: Some("prod".into()),
        ..target(None)
    };
    assert_eq!(env.id(), "acme/api@prod:CLAUDE_CODE_OAUTH_TOKEN");
    assert!(env.matches("Acme/API@prod:claude_code_oauth_token"));
    assert!(!target(None).matches(&env.id()));
}

#[test]
fn fingerprints_are_short_and_stable() {
    assert_eq!(fingerprint("x"), fingerprint("x"));
    assert_ne!(fingerprint("x"), fingerprint("y"));
    assert_eq!(fingerprint("x").len(), 12);
}

#[test]
fn an_unreadable_file_is_an_error_not_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(STATE_FILE), "{").unwrap();
    assert!(CiStore::new(dir.path()).load().is_err());
}

#[test]
fn plan_refuses_a_pinned_account_that_is_disabled() {
    let mut off = account("1", "a@x", Some(50.0));
    off.disabled = true;
    match plan_target(&target(Some("a@x")), &[off]) {
        Action::Fail(why) => assert!(why.contains("disabled"), "{why}"),
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[test]
fn an_unchanged_sync_clears_an_old_error() {
    let accounts = [account("1", "a@x", Some(50.0))];
    let stale = Target {
        pushed: pushed("a@x", &accounts[0].token),
        last_error: Some("HTTP 502".into()),
        ..target(None)
    };
    let (_dir, store) = seeded_store(vec![stale]);
    let out = sync(
        &store,
        &|| Ok(accounts.to_vec()),
        &|_, _| Ok(()),
        None,
        false,
        false,
    )
    .unwrap();
    assert_eq!(out[0].result, "unchanged");
    assert_eq!(store.load().unwrap()[0].last_error, None);
}

#[test]
fn a_hand_edited_target_that_gh_would_read_as_a_flag_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bad = serde_json::json!({"schemaVersion": 1, "targets": [{
        "repo": "-x/y", "secret": "CLAUDE_CODE_OAUTH_TOKEN", "added": "2026-12-22T00:00:00Z"
    }]});
    std::fs::write(dir.path().join(STATE_FILE), bad.to_string()).unwrap();
    assert!(CiStore::new(dir.path()).load().is_err());
}

#[test]
fn gh_error_text_never_shows_the_token_or_control_characters() {
    let line = "\u{1b}[31mbad token sk-ant-oat01-SECRET\u{7}";
    let clean = super::forge::clean_error(line, Some("sk-ant-oat01-SECRET"));
    assert!(!clean.contains("SECRET"), "{clean}");
    assert!(!clean.chars().any(char::is_control), "{clean}");
    assert!(super::forge::clean_error(&"x".repeat(1000), None).len() <= 300);
}

#[test]
fn gitlab_projects_may_nest_groups() {
    let gl = Forge::Gitlab;
    for (input, want) in [
        ("acme/api", "acme/api"),
        (
            "https://gitlab.com/acme/backend/api.git",
            "acme/backend/api",
        ),
        ("git@gitlab.com:acme/backend/api.git", "acme/backend/api"),
        ("gitlab.com/acme/api/", "acme/api"),
    ] {
        assert_eq!(gl.normalize_repo(input).unwrap(), want, "{input}");
    }
    for bad in ["acme", "acme//api", "acme/-x", "acme/api;rm", "acme/../x"] {
        assert!(gl.normalize_repo(bad).is_err(), "{bad}");
    }
    assert!(Forge::Github.normalize_repo("acme/backend/api").is_err());
}

#[test]
fn gitlab_keys_keep_case_and_scopes_allow_wildcards() {
    let gl = Forge::Gitlab;
    assert_eq!(
        gl.normalize_secret_name(" Claude_Token ").unwrap(),
        "Claude_Token"
    );
    assert_eq!(gl.normalize_secret_name("GITHUB_X").unwrap(), "GITHUB_X");
    for bad in ["", "A-B", "A B", "A;B"] {
        assert!(gl.normalize_secret_name(bad).is_err(), "{bad}");
    }
    assert_eq!(gl.normalize_environment("review/*").unwrap(), "review/*");
    for bad in ["", "-x", "a;b", "a$b"] {
        assert!(gl.normalize_environment(bad).is_err(), "{bad}");
    }
}

#[test]
fn gitlab_urls_pick_gitlab() {
    assert_eq!(
        Forge::from_input(" https://gitlab.com/acme/api", Forge::Github),
        Forge::Gitlab
    );
    assert_eq!(Forge::from_input("acme/api", Forge::Github), Forge::Github);
    assert_eq!(Forge::from_input("acme/api", Forge::Gitlab), Forge::Gitlab);
}

#[test]
fn gitlab_target_ids_are_prefixed_and_files_without_forge_read_as_github() {
    let gl = Target {
        forge: Forge::Gitlab,
        repo: "acme/backend/api".into(),
        environment: Some("review/*".into()),
        ..target(None)
    };
    assert_eq!(
        gl.id(),
        "gitlab:acme/backend/api@review/*:CLAUDE_CODE_OAUTH_TOKEN"
    );
    assert!(!target(None).matches(&gl.id()));

    let dir = tempfile::tempdir().unwrap();
    let store = CiStore::new(dir.path());
    store
        .update(|_| Ok((vec![target(None), gl.clone()], ())))
        .unwrap();
    let text = std::fs::read_to_string(dir.path().join(STATE_FILE)).unwrap();
    assert_eq!(text.matches("\"forge\"").count(), 1, "{text}");
    assert_eq!(store.load().unwrap(), vec![target(None), gl]);
}

#[test]
fn a_gitlab_target_with_a_github_only_shape_is_refused_on_load() {
    let dir = tempfile::tempdir().unwrap();
    let bad = serde_json::json!({"schemaVersion": 1, "targets": [{
        "forge": "gitlab", "repo": "acme/api", "secret": "--masked",
        "added": "2026-12-22T00:00:00Z"
    }]});
    std::fs::write(dir.path().join(STATE_FILE), bad.to_string()).unwrap();
    assert!(CiStore::new(dir.path()).load().is_err());
}
