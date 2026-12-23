//! `haryx ai --provider codex …`: the command side of [`haryx_core::provider::codex`].

use std::io::BufRead;

use haryx_core::Error;
use haryx_core::provider::codex::helper::{self, Settle};
use haryx_core::provider::codex::limits::{self, Reading};
use haryx_core::provider::codex::login::{self, LoginMode};
use haryx_core::provider::codex::refresh::Endpoints;
use haryx_core::provider::codex::switch::{self, Capture, Repair};
use haryx_core::provider::codex::{self, Account, CodexStore, Kind, autoswitch, history, sessions};
use haryx_core::switcher::prompt_secret;
use haryx_core::usage_history::report;
use serde_json::{Value, json};

use super::accounts::fail;
use super::profile_view::print_json;
use super::{CommandError, guard};
use crate::cli::CodexAction;

const CMD: &str = "haryx ai --provider codex";

pub fn run(action: &CodexAction, json: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    let store = CodexStore::from_process().map_err(fail)?;
    let now = jiff::Timestamp::now().as_second();
    match action {
        CodexAction::List => list(&store, json, now),
        CodexAction::Add {
            alias,
            device,
            again,
        } => {
            let into = again
                .as_deref()
                .map(|a| store.resolve(a).map(|a| a.num))
                .transpose()
                .map_err(fail)?;
            let mode = if *device {
                LoginMode::DeviceCode
            } else {
                LoginMode::Browser
            };
            let (account, saved) =
                login::add_chatgpt(&store, mode, alias.as_deref(), into, now).map_err(fail)?;
            report_added(&store, &account, saved, json, now)
        }
        CodexAction::AddKey { key, alias } => {
            let key = read_key(key.as_deref())?;
            let (account, saved) =
                login::add_api_key(&store, &key, alias.as_deref(), now).map_err(fail)?;
            report_added(&store, &account, saved, json, now)
        }
        CodexAction::Import { alias } => {
            let (account, saved) =
                switch::save_current(&store, alias.as_deref(), now).map_err(fail)?;
            report_saved(&store, &account, saved, json, false)
        }
        CodexAction::Switch { account } => switch_to(&store, account, json, now).map(|_| ()),
        CodexAction::Run { account, args } => run_codex(&store, account.as_deref(), args, now),
        CodexAction::Handoff { session, account } => handoff(&store, session, account, now),
        CodexAction::Sessions { limit } => {
            list_sessions(&store, *limit, json);
            Ok(())
        }
        CodexAction::Alias { account, name } => {
            let a = store.set_alias(account, name.as_deref()).map_err(fail)?;
            report_account(&store, &a, json, &format!("Codex account {}", a.display()))
        }
        CodexAction::Remove {
            account,
            everywhere,
        } => {
            if *everywhere {
                let num = store.resolve(account).map_err(fail)?.num;
                super::sync::remove_everywhere("codex", &num.to_string()).map_err(fail)?;
            }
            let a = store.remove(account).map_err(fail)?;
            if json {
                print_json(&json!({"schemaVersion": 1, "removed": a.num, "provider": "codex"}));
            } else {
                println!("Removed Codex account {} ({}).", a.display(), a.name());
                super::sync::print_everywhere(*everywhere);
            }
            Ok(())
        }
        CodexAction::Usage {
            by,
            since,
            account,
            project,
        } => usage_report(&store, by, since, account.as_deref(), project.clone(), json),
        CodexAction::Auto {
            on,
            threshold,
            api_keys,
        } => auto(&store, *on, *threshold, *api_keys, json),
        CodexAction::Repair => {
            let r = switch::repair(&store).map_err(fail)?;
            if json {
                print_json(
                    &json!({"schemaVersion": 1, "provider": "codex", "repair": repair_json(&r)}),
                );
            } else {
                println!(
                    "{}",
                    repair_message(&r).unwrap_or_else(|| "Nothing to repair.".into())
                );
            }
            Ok(())
        }
        CodexAction::RestartServer => restart_server(&store, json),
        CodexAction::Doctor => doctor(&store, json),
    }
}

/// One account in `list --json` (`packages/contracts/haryx/accounts-codex.json`). No token, ever.
fn account_json(a: &Account, active: Option<i64>, reading: Option<&Reading>) -> Value {
    json!({
        "num": a.num,
        "alias": a.alias,
        "active": Some(a.num) == active,
        "provider": "codex",
        "credential": a.credential.name(),
        "email": a.email,
        "plan": reading.and_then(|r| r.plan.clone()).or_else(|| a.plan.clone()),
        "keyHint": a.key_hint,
        "signedIn": a.signed_in,
        "usage": match (a.credential, reading) {
            (Kind::ChatGpt, Some(r)) => limits::usage_json(r),
            _ => Value::Null,
        },
    })
}

/// What one look at the accounts did and found: the repair, an auto-switch, the background server.
struct Look {
    repaired: Repair,
    auto: Option<(autoswitch::Decision, switch::Switched)>,
    settled: Settle,
    accounts: Vec<Account>,
    active: Option<i64>,
    readings: std::collections::BTreeMap<i64, Reading>,
}

fn look(store: &CodexStore, now: i64) -> Result<Look, CommandError> {
    // A running session may have signed the live Codex back in as another account.
    let repaired = switch::repair(store).map_err(fail)?;
    let readings = limits::read_all(store, &Endpoints::from_env(), now, true);
    let auto = autoswitch::check(store, &readings, now).map_err(fail)?;
    // A restart held back by running sessions happens on the first look after they end.
    let settled = helper::settle(store);
    let (accounts, active) = store.list().map_err(fail)?;
    Ok(Look {
        repaired,
        auto,
        settled,
        accounts,
        active,
        readings,
    })
}

fn list_json(look: &Look) -> Value {
    json!({
        "schemaVersion": 1,
        "provider": "codex",
        "active": look.active,
        "accounts": look
            .accounts
            .iter()
            .map(|a| account_json(a, look.active, look.readings.get(&a.num)))
            .collect::<Vec<_>>(),
    })
}

/// `list --json`'s payload, after the same look `list` takes (also a part of `haryx ai accounts`).
pub(super) fn list_payload(store: &CodexStore, now: i64) -> Result<Value, CommandError> {
    look(store, now).map(|l| list_json(&l))
}

fn list(store: &CodexStore, json: bool, now: i64) -> Result<(), CommandError> {
    let look = look(store, now)?;
    if json {
        print_json(&list_json(&look));
        return Ok(());
    }
    let Look {
        repaired,
        auto,
        settled,
        accounts,
        active,
        readings,
    } = look;
    if let Some(msg) = repair_message(&repaired) {
        eprintln!("{msg}");
    }
    if let Some((decision, _)) = &auto {
        eprintln!("{}", autoswitch::message(decision));
    }
    if let Some(msg) = settled_note(&settled, "the previous account") {
        eprintln!("{msg}");
    }
    if accounts.is_empty() {
        println!("No Codex accounts yet. Add one: {CMD} add (or add-key)");
        return Ok(());
    }
    for a in &accounts {
        let mark = if Some(a.num) == active { "*" } else { " " };
        let plan = readings
            .get(&a.num)
            .and_then(|r| r.plan.clone())
            .or_else(|| a.plan.clone())
            .map(|p| format!(" [{p}]"))
            .unwrap_or_default();
        let state = if a.signed_in {
            String::new()
        } else {
            format!("  signed out: {CMD} add --again {}", a.num)
        };
        println!(
            "{mark} {} {}{plan}{}{state}",
            a.display(),
            a.name(),
            readings.get(&a.num).map(limits_line).unwrap_or_default()
        );
    }
    Ok(())
}

fn limits_line(r: &Reading) -> String {
    let pct = |w: &Option<limits::Window>| w.as_ref().map(|w| format!("{:.0}%", w.used_pct));
    match (pct(&r.five_hour), pct(&r.seven_day)) {
        (None, None) => String::new(),
        (five, week) => format!(
            "  5h {}  week {}",
            five.unwrap_or_else(|| "-".into()),
            week.unwrap_or_else(|| "-".into())
        ),
    }
}

/// Report a new sign-in, after making it the one `codex` uses when that loses nothing
/// ([`switch::activate_added`]). The sign-in is saved either way, so a failure there is a warning.
fn report_added(
    store: &CodexStore,
    account: &Account,
    saved: codex::store::Saved,
    json: bool,
    now: i64,
) -> Result<(), CommandError> {
    let previous = match switch::activate_added(store, account, now) {
        Ok(done) => done.map(|d| d.previous),
        Err(e) => {
            eprintln!("Saved, but Codex was not switched to it: {e}");
            None
        }
    };
    if let Some(previous) = &previous
        && !json
    {
        let old = previous
            .as_ref()
            .map_or("the previous sign-in".to_owned(), Account::name);
        if let Some(msg) = helper::message(&helper::settle(store), &old) {
            eprintln!("{msg}");
        }
    }
    report_saved(store, account, saved, json, previous.is_some())
}

fn report_saved(
    store: &CodexStore,
    account: &Account,
    saved: codex::store::Saved,
    json: bool,
    activated: bool,
) -> Result<(), CommandError> {
    let verb = match saved {
        codex::store::Saved::Added => "Added",
        codex::store::Saved::Updated => "Updated",
    };
    let next = if activated {
        "Codex now uses it.".to_owned()
    } else {
        format!("Switch to it: {CMD} switch {}", account.num)
    };
    report_account(
        store,
        account,
        json,
        &format!(
            "{verb} Codex account {} ({}). {next}",
            account.display(),
            account.name()
        ),
    )
}

fn report_account(
    store: &CodexStore,
    account: &Account,
    json: bool,
    text: &str,
) -> Result<(), CommandError> {
    if json {
        let active = store.list().ok().and_then(|(_, active)| active);
        print_json(&json!({"schemaVersion": 1, "account": account_json(account, active, None)}));
    } else {
        println!("{text}");
    }
    Ok(())
}

fn switch_to(
    store: &CodexStore,
    target: &str,
    json: bool,
    now: i64,
) -> Result<Account, CommandError> {
    let done = switch::switch(store, target, now).map_err(fail)?;
    let backup = match &done.captured {
        Capture::BackedUp(path) => Some(path.display().to_string()),
        _ => None,
    };
    let backup_note = backup.as_ref().map(|p| {
        format!("Codex was signed in with a sign-in HaryX can't keep; it was copied to {p}.")
    });
    let old = done
        .previous
        .as_ref()
        .map_or("the previous account".to_owned(), Account::name);
    let settled = helper::settle(store);
    let running = helper::message(&settled, &old).or_else(|| {
        let holding = helper::running(store.codex_home()).holding;
        switch::running_warning(done.previous.as_ref(), &holding)
    });
    if json {
        // The apps show `warning` as it is, so the backup note goes there too.
        let warning = [backup_note.clone(), running.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        print_json(&json!({
            "schemaVersion": 1,
            "provider": "codex",
            "active": done.account.num,
            "savedNew": match &done.captured { Capture::SavedNew(a) => Some(a.num), _ => None },
            "backup": backup,
            "warning": (!warning.is_empty()).then(|| warning.join(" ")),
            "helper": settled.name(),
            "helperSessions": settled.sessions(),
        }));
    } else {
        if let Capture::SavedNew(a) = &done.captured {
            eprintln!(
                "Codex was signed in as {}, which HaryX didn't know; saved it as account {}.",
                a.name(),
                a.display()
            );
        }
        if let Some(note) = backup_note {
            eprintln!("{note}");
        }
        println!(
            "Codex now uses {} {}.",
            done.account.display(),
            done.account.name()
        );
        if let Some(w) = running {
            eprintln!("{w}");
        }
    }
    Ok(done.account)
}

fn run_codex(
    store: &CodexStore,
    target: Option<&str>,
    args: &[String],
    now: i64,
) -> Result<(), CommandError> {
    haryx_core::session_manager::redirect_stdout_until_exec();
    match target {
        Some(target) => {
            switch_to(store, target, false, now)?;
        }
        None => {
            switch::repair(store).map_err(fail)?;
            let readings = limits::read_all(store, &Endpoints::from_env(), now, true);
            if let Some((decision, _)) = autoswitch::check(store, &readings, now).map_err(fail)? {
                eprintln!("{}", autoswitch::message(&decision));
            }
            if let Some(msg) = settled_note(&helper::settle(store), "the previous account") {
                eprintln!("{msg}");
            }
        }
    }
    login::exec_codex(store, args).map_err(fail)
}

/// A settle worth mentioning on a look that switched nothing: a restart that happened or failed. A
/// restart still held back was reported by the switch that caused it.
fn settled_note(settled: &Settle, old: &str) -> Option<String> {
    match settled {
        Settle::Restarted | Settle::Failed(_) => helper::message(settled, old),
        Settle::Current | Settle::Waiting(_) => None,
    }
}

fn restart_server(store: &CodexStore, json: bool) -> Result<(), CommandError> {
    let restarted = helper::restart_now(store).map_err(|e| fail(Error::Validation(e)))?;
    if json {
        print_json(&json!({"schemaVersion": 1, "provider": "codex", "restarted": restarted}));
    } else if restarted {
        println!("Restarted Codex's background server; new codex sessions use the active account.");
    } else {
        println!("Codex's background server isn't running; nothing to restart.");
    }
    Ok(())
}

fn handoff(store: &CodexStore, session: &str, account: &str, now: i64) -> Result<(), CommandError> {
    if !valid_session_id(session) {
        return Err(fail(Error::Validation(format!(
            "'{session}' is not a Codex session id"
        ))));
    }
    haryx_core::session_manager::redirect_stdout_until_exec();
    switch_to(store, account, false, now)?;
    // `--` ends Codex's options: the id can never be read as a flag.
    login::exec_codex(store, &resume_args(session)).map_err(fail)
}

/// A Codex session id or name as `codex resume` takes it: a letter or digit first (never a `-`,
/// which Codex would read as an option), then letters, digits, `-` and `_`.
fn valid_session_id(session: &str) -> bool {
    session.len() <= MAX_SESSION_ID
        && session
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

const MAX_SESSION_ID: usize = 80;

fn resume_args(session: &str) -> [String; 3] {
    ["resume".to_owned(), "--".to_owned(), session.to_owned()]
}

fn list_sessions(store: &CodexStore, limit: usize, json: bool) {
    let found = sessions::recent(store, limit);
    if json {
        print_json(&sessions::report_json(&found));
        return;
    }
    if found.is_empty() {
        println!("No Codex sessions yet.");
        return;
    }
    for r in &found {
        let s = &r.session;
        let account = r
            .account
            .as_ref()
            .map_or_else(|| "unknown account".to_owned(), Account::display);
        let when = jiff::Timestamp::from_second(s.updated)
            .map(|t| t.strftime("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        let limit = if r.limit_reached() {
            "  LIMIT REACHED"
        } else {
            ""
        };
        println!(
            "{}  {when}  {account}  {}  {}{}{limit}",
            s.id,
            s.model.as_deref().unwrap_or("-"),
            s.cwd,
            r.reading.as_ref().map(limits_line).unwrap_or_default()
        );
    }
    if found.iter().any(sessions::Recent::limit_reached) {
        println!("Continue one on another account: {CMD} handoff <session-id> <num|alias>");
    }
}

fn repair_json(r: &Repair) -> Value {
    match r {
        Repair::Clean => json!({"result": "clean"}),
        Repair::Idle => json!({"result": "idle"}),
        Repair::Adopted(a) => json!({"result": "adopted", "active": a.num}),
        Repair::Reinstalled { intruder, active } => {
            json!({"result": "reinstalled", "intruder": intruder.num, "active": active.num})
        }
        Repair::Unknown(who) => json!({"result": "unknown", "email": who}),
    }
}

fn repair_message(r: &Repair) -> Option<String> {
    match r {
        Repair::Reinstalled { intruder, active } => Some(format!(
            "A running Codex session signed back in as {}; HaryX switched it back to {}. Restart \
             that session to use {}.",
            intruder.name(),
            active.name(),
            active.name()
        )),
        Repair::Unknown(who) => Some(format!(
            "Codex is signed in as {who}, which HaryX doesn't know. Save it: {CMD} import"
        )),
        Repair::Adopted(a) => Some(format!(
            "Codex is signed in as {}; marked active.",
            a.name()
        )),
        Repair::Clean | Repair::Idle => None,
    }
}

/// A key from the argument, stdin (`-`), or a hidden prompt.
/// A key given on the command line is visible to other local users (`ps`) and kept in shell history.
const ARGV_KEY_WARNING: &str = "Warning: an API key on the command line can be seen by other \
     users of this computer and stays in your shell history. Next time, pipe it in: \
     `haryx ai --provider codex add-key -`, or run add-key with no key to be asked for it.";

fn read_key(given: Option<&str>) -> Result<String, CommandError> {
    let key = match given {
        Some("-") => {
            let mut line = String::new();
            std::io::stdin()
                .lock()
                .read_line(&mut line)
                .map_err(|e| fail(Error::Io(e)))?;
            line.trim().to_owned()
        }
        Some(k) => {
            eprintln!("{ARGV_KEY_WARNING}");
            k.trim().to_owned()
        }
        None => prompt_secret("OpenAI API key: ")
            .unwrap_or_default()
            .trim()
            .to_owned(),
    };
    if key.is_empty() {
        return Err(fail(Error::Validation("no key given".into())));
    }
    Ok(key)
}

fn usage_report(
    store: &CodexStore,
    by: &str,
    since: &str,
    account: Option<&str>,
    project: Option<String>,
    json: bool,
) -> Result<(), CommandError> {
    let now = jiff::Timestamp::now().as_second();
    let since = report::parse_since(since, now).ok_or_else(|| CommandError {
        message: format!(
            "Error: --since takes 24h, 7d, 30d, all or a date (YYYY-MM-DD), not {since:?}"
        ),
        exit_code: 2,
    })?;
    let by = report::By::parse(by).ok_or_else(|| CommandError {
        message: "Error: --by takes account, project, session, model or day".into(),
        exit_code: 2,
    })?;
    let account = account
        .map(|a| store.resolve(a).map(|a| a.num))
        .transpose()
        .map_err(fail)?;
    let q = report::Query {
        since,
        by,
        account,
        project,
    };
    let payload = history::report_json(&history::rows(store, since), &q);
    if json {
        print_json(&payload);
        return Ok(());
    }
    print_usage(&payload);
    Ok(())
}

fn print_usage(payload: &Value) {
    let rows = payload["rows"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        println!("No Codex usage in this period.");
        return;
    }
    let num = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
    for r in rows.iter().chain(std::iter::once(&payload["total"])) {
        let key = r["key"].as_str().unwrap_or("total");
        let cost = r["cost"]
            .as_f64()
            .map_or_else(|| "-".into(), |c| format!("~${c:.2}"));
        println!(
            "{key:<24} {:>12} tokens  in {} (cached {})  out {} (reasoning {})  {cost}",
            num(r, "tokens"),
            num(r, "input"),
            num(r, "cachedInput"),
            num(r, "output"),
            num(r, "reasoning"),
        );
    }
    println!(
        "Costs are estimates at OpenAI API prices ({}); ChatGPT plans are not billed per token.",
        payload["pricesAsOf"].as_str().unwrap_or("?")
    );
}

/// The used % at which Codex auto-switch moves on: 50–100, as both apps offer it. Lower would
/// switch away from an account with half its window left.
fn codex_threshold(value: f64) -> Result<f64, CommandError> {
    if value.is_finite() && (50.0..=100.0).contains(&value) {
        Ok(value)
    } else {
        Err(fail(Error::Validation(format!(
            "threshold must be between 50 and 100, got {value}"
        ))))
    }
}

fn auto(
    store: &CodexStore,
    on: Option<bool>,
    threshold: Option<f64>,
    api_keys: Option<bool>,
    json: bool,
) -> Result<(), CommandError> {
    let mut settings = store.settings().map_err(fail)?;
    let changed = on.is_some() || threshold.is_some() || api_keys.is_some();
    if let Some(on) = on {
        settings.auto_switch = on;
    }
    if let Some(t) = threshold {
        settings.threshold = codex_threshold(t)?;
    }
    if let Some(k) = api_keys {
        settings.api_keys_as_overflow = k;
    }
    if changed {
        store.set_settings(settings.clone()).map_err(fail)?;
    }
    // Auto-switch runs in the background agent too, so it works with HaryX closed.
    if on == Some(true) {
        match super::wake::ensure_agent() {
            Ok(Some(path)) if !json => {
                println!("Installed the background agent: {}", path.display())
            }
            Ok(_) => {}
            Err(e) => eprintln!(
                "Auto-switch is on, but the background agent could not be installed ({}); it runs \
                 only while HaryX or a haryx command looks.",
                e.message
            ),
        }
    }
    if json {
        print_json(&json!({
            "schemaVersion": 1,
            "provider": "codex",
            "autoSwitch": settings.auto_switch,
            "threshold": settings.threshold,
            "apiKeysAsOverflow": settings.api_keys_as_overflow,
        }));
    } else {
        println!(
            "Codex auto-switch: {} at {:.0}%; API keys as overflow: {}.",
            if settings.auto_switch { "on" } else { "off" },
            settings.threshold,
            if settings.api_keys_as_overflow {
                "on"
            } else {
                "off"
            },
        );
    }
    Ok(())
}

fn doctor(store: &CodexStore, json: bool) -> Result<(), CommandError> {
    let bin = store.codex_bin().ok();
    let version = bin.as_deref().and_then(login::codex_version);
    let live = store.live().map(|l| l.config());
    let running = codex::running::running();
    if json {
        print_json(&json!({
            "schemaVersion": 1,
            "provider": "codex",
            "installed": bin.is_some(),
            "path": bin.as_ref().map(|p| p.display().to_string()),
            "version": version,
            "codexHome": store.codex_home().display().to_string(),
            "store": live.as_ref().ok().map(|c| c.mode.name()),
            "layout": live.as_ref().ok().map(|c| format!("{:?}", c.layout).to_ascii_lowercase()),
            "storeError": live.as_ref().err().map(ToString::to_string),
            "running": running,
        }));
        return Ok(());
    }
    match (&bin, &version) {
        (Some(path), Some(v)) => println!("Codex CLI {v}: {}", path.display()),
        (Some(path), None) => println!("Codex CLI at {} did not report a version", path.display()),
        (None, _) => println!(
            "Codex CLI is not installed. Install it: {}",
            codex::INSTALL_HINT
        ),
    }
    println!("CODEX_HOME: {}", store.codex_home().display());
    match &live {
        Ok(c) => println!(
            "Sign-in store: {} ({:?} keyring layout)",
            c.mode.name(),
            c.layout
        ),
        Err(e) => println!("Sign-in store: unreadable config ({e})"),
    }
    if !running.is_empty() {
        println!("Running: {}", running.join(", "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_handoff_session_id_never_reads_as_an_option() {
        use super::{resume_args, valid_session_id};
        assert!(valid_session_id("0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b"));
        assert!(valid_session_id("my_session-2"));
        for bad in ["", "-c", "--config=x", "_x", "a b", "x;rm", &"a".repeat(81)] {
            assert!(!valid_session_id(bad), "{bad}");
        }
        assert_eq!(resume_args("abc"), ["resume", "--", "abc"]);
    }

    use super::*;
    use haryx_core::provider::codex::limits::{Source, Window};

    const FIXTURE: &str =
        include_str!("../../../../../packages/contracts/haryx/accounts-codex.json");

    fn keys(v: &Value) -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    }

    fn account(num: i64, credential: Kind) -> Account {
        Account {
            num,
            alias: None,
            credential,
            email: (credential == Kind::ChatGpt).then(|| "a@x.com".into()),
            plan: None,
            account_id: None,
            user_id: None,
            key_hint: (credential == Kind::ApiKey).then(|| "abcd".into()),
            key_fingerprint: None,
            signed_in: true,
            rev: 1,
            added_at: 0,
        }
    }

    #[test]
    fn list_json_matches_the_contract() {
        let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
        let reading = Reading {
            five_hour: Some(Window {
                used_pct: 40.0,
                window_s: Some(18_000),
                resets_at: Some(1_796_000_000),
            }),
            seven_day: Some(Window {
                used_pct: 10.0,
                window_s: Some(604_800),
                resets_at: Some(1_796_400_000),
            }),
            plan: Some("plus".into()),
            source: Source::Api,
            read_at: 1_795_990_000,
        };
        let chatgpt = account_json(&account(1, Kind::ChatGpt), Some(1), Some(&reading));
        let key = account_json(&account(2, Kind::ApiKey), Some(1), None);
        let f_chatgpt = &fixture["accounts"][0];
        let f_key = &fixture["accounts"][1];
        assert_eq!(keys(&chatgpt), keys(f_chatgpt));
        assert_eq!(keys(&key), keys(f_key));
        assert_eq!(keys(&chatgpt["usage"]), keys(&f_chatgpt["usage"]));
        assert_eq!(
            keys(&chatgpt["usage"]["fiveHour"]),
            keys(&f_chatgpt["usage"]["fiveHour"])
        );
        assert_eq!(key["usage"], Value::Null);
        assert_eq!(fixture["schemaVersion"], 1);
        assert_eq!(chatgpt["credential"], f_chatgpt["credential"]);
        assert_eq!(key["credential"], f_key["credential"]);
        let text = serde_json::to_string(&chatgpt).unwrap();
        assert!(
            !text.contains("token"),
            "no token field in the account JSON"
        );
    }
}
