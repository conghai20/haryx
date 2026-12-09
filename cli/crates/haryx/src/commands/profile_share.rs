//! `haryx ai profile agents share`: give one agent the skills and MCP servers others have. Shape:
//! `packages/contracts/haryx/agent-share-plan.json`. Plan: `docs/agent-share-plan.md`.

use std::io::IsTerminal;

use haryx_core::Error;
use haryx_core::agents::share::{self, Action, Outcome, ShareRequest, Verb};
use haryx_core::agents::{self, AgentEnv, AgentId, Kind};
use haryx_core::printer::{accent, bolded, muted, warning, yellowed};
use haryx_core::profile::ProfileEnv;
use serde_json::{Value, json};

use super::CommandError;
use super::accounts::fail;
use super::profile::confirm_prompt;
use super::profile_view::print_json;

/// What `profile agents share` was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareQuery {
    pub to: AgentId,
    pub from: Option<AgentId>,
    pub kind: Option<Kind>,
    pub names: Vec<String>,
    pub replace: bool,
    pub dry_run: bool,
    pub yes: bool,
    pub json: bool,
}

pub fn run(env: &ProfileEnv, query: &ShareQuery) -> Result<(), CommandError> {
    let agent_env = AgentEnv::from_process().map_err(fail)?;
    let inventory = agents::read(&agent_env);
    let request = ShareRequest {
        to: Some(query.to),
        from: query.from,
        kind: query.kind,
        names: query.names.clone(),
        replace: query.replace,
    };
    let actions = share::plan(&agent_env, &inventory, &request).map_err(fail)?;
    let writes = actions.iter().filter(|a| a.skip.is_none()).count();
    if query.dry_run || writes == 0 {
        return report(query, &actions, None);
    }
    if !query.json {
        print_plan(query.to, &actions);
    }
    if !query.yes {
        if !std::io::stdin().is_terminal() {
            return Err(fail(Error::Validation(
                "Re-run with --yes to write these, or --dry-run to only look".into(),
            )));
        }
        confirm_prompt(&format!(
            "Share {writes} item(s) with {}? [y/N] ",
            query.to.name()
        ))?;
    }
    let outcome = share::apply(env, query.to, &actions).map_err(fail)?;
    report(query, &actions, Some(&outcome))?;
    // With --json the failure is in the document (`failed`), and the apps need the backup id from
    // it to offer Undo, so the exit status stays 0.
    if query.json {
        return Ok(());
    }
    match &outcome.failed {
        Some((name, message)) => Err(CommandError {
            message: format!("Stopped at {name}: {message}"),
            exit_code: 1,
        }),
        None => Ok(()),
    }
}

fn report(
    query: &ShareQuery,
    actions: &[Action],
    outcome: Option<&Outcome>,
) -> Result<(), CommandError> {
    if query.json {
        print_json(&to_json(query.to, actions, outcome));
        return Ok(());
    }
    match outcome {
        None => print_plan(query.to, actions),
        Some(o) => print_outcome(query.to, o),
    }
    Ok(())
}

pub fn to_json(to: AgentId, actions: &[Action], outcome: Option<&Outcome>) -> Value {
    json!({
        "schemaVersion": 1,
        "to": to.as_str(),
        "dryRun": outcome.is_none(),
        "backupId": outcome.map(|o| o.backup_id.clone()),
        "done": outcome.map(|o| o.done.clone()).unwrap_or_default(),
        "actions": actions.iter().map(action_json).collect::<Vec<_>>(),
        "failed": outcome.and_then(|o| o.failed.as_ref()).map(|(name, message)| json!({
            "name": name,
            "message": message,
        })),
    })
}

fn action_json(a: &Action) -> Value {
    json!({
        "kind": a.kind.as_str(),
        "name": a.name,
        "from": a.from.map(|f| f.as_str()),
        "action": a.verb.as_str(),
        "target": a.target,
        "secret": a.secret,
        "notes": a.notes,
        "skipReason": a.skip.map(|s| s.as_str()),
        "snippet": a.snippet,
    })
}

fn verb_words(a: &Action) -> String {
    match a.verb {
        Verb::Link => format!("link into {}", parent(&a.target)),
        Verb::Copy => format!("copy into {}", parent(&a.target)),
        Verb::Add => format!("add to {}", a.target),
        Verb::Replace => format!("replace in {}", a.target),
        Verb::Skip => format!(
            "skip: {}",
            a.skip.map(|s| s.as_str()).unwrap_or("nothing to do")
        ),
    }
}

/// `~/.codex/skills/x` → `~/.codex/skills`.
fn parent(target: &str) -> &str {
    target.rsplit_once('/').map(|(p, _)| p).unwrap_or(target)
}

fn print_plan(to: AgentId, actions: &[Action]) {
    println!("{}", bolded(&format!("Share with {}", to.name())));
    if actions.is_empty() {
        println!(
            "  {}",
            muted("Nothing to share: it already has everything.")
        );
        return;
    }
    // Plain skips (no snippet to show) fold into one line per reason; the JSON keeps each one.
    let (folded, shown): (Vec<&Action>, Vec<&Action>) = actions
        .iter()
        .partition(|a| a.skip.is_some() && a.snippet.is_none());
    for a in shown {
        let from = a
            .from
            .map(|f| format!(" from {}", f.name()))
            .unwrap_or_default();
        let line = format!(
            "  {} {}{}  {}",
            a.kind.as_str(),
            a.name,
            from,
            verb_words(a)
        );
        if a.skip.is_some() {
            println!("{}", muted(&line));
        } else {
            println!("{line}");
        }
        for note in &a.notes {
            let text = format!("      {note}");
            if a.secret && note.starts_with("holds a secret") {
                println!("{}", yellowed(&text));
            } else {
                println!("{}", muted(&text));
            }
        }
        if let Some(snippet) = &a.snippet {
            println!("      {}", muted("add it by hand:"));
            for l in snippet.lines() {
                println!("        {l}");
            }
        }
    }
    print_folded(&folded);
}

/// `12 skipped, from a plugin: a, b, c, …`
fn print_folded(folded: &[&Action]) {
    const SHOWN: usize = 4;
    let mut reasons: Vec<&str> = folded
        .iter()
        .filter_map(|a| a.skip.map(|s| s.as_str()))
        .collect();
    reasons.dedup();
    reasons.sort_unstable();
    reasons.dedup();
    for reason in reasons {
        let names: Vec<&str> = folded
            .iter()
            .filter(|a| a.skip.map(|s| s.as_str()) == Some(reason))
            .map(|a| a.name.as_str())
            .collect();
        let more = if names.len() > SHOWN { ", …" } else { "" };
        let listed = names
            .iter()
            .take(SHOWN)
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        println!(
            "  {}",
            muted(&format!(
                "{} skipped ({reason}): {listed}{more}",
                names.len()
            ))
        );
    }
}

fn print_outcome(to: AgentId, o: &Outcome) {
    println!(
        "{} {} item(s) with {}. Undo: {}",
        accent("Shared"),
        o.done.len(),
        to.name(),
        bolded(&format!(
            "{} profile rollback {}",
            haryx_core::AI_PROG,
            o.backup_id
        ))
    );
    if let Some((name, message)) = &o.failed {
        warning(&format!(
            "Stopped at {name}: {message}. The earlier ones were kept; rollback undoes them."
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Every key the contract fixture uses is one this command writes.
    #[test]
    fn contract_fixture_keys_are_written() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../../packages/contracts/haryx/agent-share-plan.json"
        ))
        .unwrap();
        let ours = to_json(AgentId::Antigravity, &[], None);
        let keys = |v: &Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
        assert_eq!(keys(&fixture), keys(&ours));
        assert_eq!(ours["dryRun"], true);
        assert!(ours["backupId"].is_null() && ours["failed"].is_null());
        let action = &fixture["actions"][0];
        let want = [
            "kind",
            "name",
            "from",
            "action",
            "target",
            "secret",
            "notes",
            "skipReason",
            "snippet",
        ];
        assert_eq!(keys(action), want);
    }

    #[test]
    fn an_outcome_carries_its_backup_and_failure() {
        let o = Outcome {
            backup_id: "20261209-1".into(),
            done: vec!["a".into()],
            failed: Some(("b".into(), "disk full".into())),
        };
        let v = to_json(AgentId::Codex, &[], Some(&o));
        assert_eq!(v["dryRun"], false);
        assert_eq!(v["backupId"], "20261209-1");
        assert_eq!(v["failed"]["name"], "b");
    }
}
