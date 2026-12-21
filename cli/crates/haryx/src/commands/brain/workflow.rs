//! `haryx brain workflow …`: workflows the user's AI agents follow in the vault
//! (`docs/second-brain-workflows-plan.md`). `list --json` prints the contract
//! (`packages/contracts/haryx/brain-workflows.json`); the other verbs print `{"ok":true,…}`.

use haryx_core::PROG;
use haryx_core::agents::env::AgentEnv;
use haryx_core::brain::workflow::{
    self, DIR, Workflow, WorkflowError, WorkflowList, WorkflowState, generate, run, schedule,
};
use haryx_core::printer::{accent, dimmed};
use serde_json::json;

use super::{Ctx, Failure, fail, ok_json, require_vault, warn_text};
use haryx_core::brain::config::{Repeat, WorkflowSchedule};

use crate::cli::{ScheduleArgs, WorkflowVerb};

impl From<WorkflowError> for Failure {
    fn from(e: WorkflowError) -> Self {
        let code = match &e {
            WorkflowError::NotFound(_) => "not-found",
            WorkflowError::Invalid(_) => "invalid",
            WorkflowError::Changed(_) => "changed",
            WorkflowError::Exists(_) => "exists",
            WorkflowError::Io(_) => "io",
            WorkflowError::Unsupported(_) => "unsupported",
            WorkflowError::Failed(_) => "failed",
        };
        fail(code, e.to_string())
    }
}

pub(super) fn run(ctx: &Ctx, verb: &WorkflowVerb) -> Result<(), Failure> {
    let vault = require_vault(&ctx.store.config())?;
    match verb {
        WorkflowVerb::List => {
            let listed = WorkflowList {
                dir: DIR.into(),
                workflows: workflow::list(&vault, &ctx.store.state()),
                presets: workflow::presets(&vault),
                providers: AgentEnv::from_process()
                    .map(|env| generate::providers(&env))
                    .unwrap_or_default(),
            };
            print_list(ctx, &listed);
            Ok(())
        }
        WorkflowVerb::Add { preset } => {
            let file = workflow::add_preset(&vault, preset)?;
            if ctx.json {
                ok_json(json!({"name": preset, "path": file}));
            } else {
                println!(
                    "Added {} to the vault. Read it, then give it to your agents with '{PROG} brain workflow apply {preset}'.",
                    accent(&file.to_string_lossy())
                );
            }
            Ok(())
        }
        WorkflowVerb::Apply { name, sha, yes } => apply(ctx, &vault, name, sha.as_deref(), *yes),
        WorkflowVerb::Remove { name, delete } => {
            let env = AgentEnv::from_process()?;
            let removed = if *delete {
                workflow::delete(&vault, &ctx.store, &env, name)?
            } else {
                workflow::remove(&ctx.store, &env, name)?
            };
            if ctx.json {
                ok_json(json!({"name": name, "removedFrom": removed, "deleted": delete}));
            } else if *delete {
                println!("Deleted {name} from the vault and from this machine's agents.");
            } else {
                println!("Your agents here no longer follow {name}. The vault keeps it.");
            }
            Ok(())
        }
        WorkflowVerb::Generate {
            provider,
            name,
            description,
            replace,
        } => {
            let env = AgentEnv::from_process()?;
            if !ctx.json {
                println!(
                    "{}",
                    dimmed(
                        "The agent reads your vault to learn how it is organised; your notes are sent to its provider. This can take a few minutes."
                    )
                );
            }
            let scratch = ctx.store.root().join("generate");
            let (path, _) = generate::generate(
                &vault,
                &scratch,
                &env,
                provider,
                name,
                description,
                *replace,
            )?;
            if ctx.json {
                let drafted = workflow::list(&vault, &ctx.store.state())
                    .into_iter()
                    .find(|w| &w.name == name);
                ok_json(json!({"name": name, "path": path, "workflow": drafted}));
            } else {
                println!(
                    "Drafted {}. Read it, then give it to your agents with '{PROG} brain workflow apply {name}'.",
                    accent(&path.to_string_lossy())
                );
            }
            Ok(())
        }
        WorkflowVerb::Run { name, provider } => {
            let env = AgentEnv::from_process()?;
            if !ctx.json {
                println!(
                    "{}",
                    dimmed(
                        "The agent reads your vault and follows the workflow without changing a note; your notes are sent to its provider. This can take a few minutes."
                    )
                );
            }
            let note = run::run(&vault, &ctx.store, &env, name, provider.as_deref(), false)?;
            if ctx.json {
                ok_json(json!({"name": name, "note": note.to_string_lossy().replace('\\', "/")}));
            } else {
                println!(
                    "Saved the answer as {}. The next sync commits it.",
                    accent(&note.to_string_lossy())
                );
            }
            Ok(())
        }
        WorkflowVerb::Schedule { name, set } => {
            let wanted = set.as_ref().map(to_schedule).transpose()?;
            schedule::set(&ctx.store, name, wanted)?;
            let listed = workflow::list(&vault, &ctx.store.state())
                .into_iter()
                .find(|w| &w.name == name);
            if ctx.json {
                ok_json(json!({"name": name, "workflow": listed}));
            } else {
                match listed
                    .as_ref()
                    .and_then(|w| w.next_run.as_deref().zip(w.schedule.as_ref()))
                {
                    Some((next, s)) => println!(
                        "{name} runs by itself here {} with {}; next {}. Background sync must be on ('{PROG} brain schedule on').",
                        schedule_text(s),
                        s.provider,
                        local_time(next)
                    ),
                    None => println!("{name} no longer runs by itself here."),
                }
            }
            Ok(())
        }
        WorkflowVerb::Diff { name } => {
            let text = workflow::diff(&vault, &ctx.store, name)?;
            if ctx.json {
                ok_json(json!({"name": name, "diff": text}));
            } else if text.is_empty() {
                println!("{name} is the same as the one applied here.");
            } else {
                print!("{text}");
            }
            Ok(())
        }
    }
}

fn to_schedule(a: &ScheduleArgs) -> Result<WorkflowSchedule, Failure> {
    let repeat: Repeat = serde_json::from_value(json!(a.repeat))
        .map_err(|_| fail("invalid", format!("Unknown repeat '{}'.", a.repeat)))?;
    Ok(WorkflowSchedule {
        provider: a.provider.clone(),
        repeat,
        time: a.at.clone(),
        weekday: a.day.clone(),
        hours: a.hours,
        since: haryx_core::autoswitch::events::iso_seconds(jiff::Timestamp::now()),
    })
}

fn schedule_text(s: &WorkflowSchedule) -> String {
    let at = s.time.as_deref().unwrap_or("");
    match s.repeat {
        Repeat::Daily => format!("every day at {at}"),
        Repeat::Weekly => format!("every {} at {at}", s.weekday.as_deref().unwrap_or("")),
        Repeat::Hours => format!("every {} hours", s.hours.unwrap_or(0)),
    }
}

/// A contract timestamp on this machine's clock, `YYYY-MM-DD HH:MM`.
fn local_time(iso: &str) -> String {
    iso.parse::<jiff::Timestamp>()
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| iso.to_owned())
}

fn print_list(ctx: &Ctx, listed: &WorkflowList) {
    if ctx.json {
        println!("{}", serde_json::to_string(listed).unwrap_or_default());
        return;
    }
    if listed.workflows.is_empty() {
        println!("No workflows in {DIR}/ yet.");
    }
    for w in &listed.workflows {
        println!("{}  {}", accent(&w.name), state_text(w));
        if let Some(d) = w.description.as_deref().or(w.problem.as_deref()) {
            println!("  {}", dimmed(d));
        }
        if let (Some(s), Some(next)) = (&w.schedule, &w.next_run) {
            println!(
                "  {}",
                dimmed(&format!(
                    "Runs {} with {}; next {}",
                    schedule_text(s),
                    s.provider,
                    local_time(next)
                ))
            );
        }
        if let Some(r) = &w.last_run {
            let what = match (&r.note, &r.error) {
                (Some(n), _) => format!("saved {n}"),
                (_, Some(e)) => warn_text(&format!("failed: {e}")),
                _ => String::new(),
            };
            println!(
                "  {}",
                dimmed(&format!("Last run {}: {what}", local_time(&r.at)))
            );
        }
    }
    let presets: Vec<&str> = listed
        .presets
        .iter()
        .filter(|p| !p.added)
        .map(|p| p.name.as_str())
        .collect();
    if !presets.is_empty() {
        println!(
            "\nPresets: {} (add one with '{PROG} brain workflow add <preset>')",
            presets.join(", ")
        );
    }
}

fn state_text(w: &Workflow) -> String {
    match w.state {
        WorkflowState::Applied => format!("applied ({})", w.agents_linked.join(", ")),
        WorkflowState::NotApplied => "not applied on this machine".into(),
        WorkflowState::Changed => warn_text("changed since applied: review it"),
        WorkflowState::Invalid => warn_text("cannot be applied"),
    }
}

fn apply(
    ctx: &Ctx,
    vault: &std::path::Path,
    name: &str,
    sha: Option<&str>,
    yes: bool,
) -> Result<(), Failure> {
    if yes && sha.is_none() {
        return Err(fail(
            "refused",
            "--yes needs --sha: the hash of the text you were shown (see 'list --json')",
        ));
    }
    if !yes {
        if ctx.json {
            return Err(fail(
                "refused",
                "--json needs --yes (and --sha of the text shown)",
            ));
        }
        let shown = workflow::read(vault, name).map_err(|p| fail("invalid", p))?;
        let diff = workflow::diff(vault, &ctx.store, name)?;
        if diff.is_empty() {
            return finish(ctx, vault, name, Some(&shown.sha256));
        }
        println!(
            "{}",
            if diff == shown.text {
                "Your AI agents on this machine will follow:\n"
            } else {
                "Changes since it was applied here:\n"
            }
        );
        print!("{diff}");
        let answer = haryx_core::switcher::prompt("\nApply it? [y/N] ").unwrap_or_default();
        if !answer.trim().eq_ignore_ascii_case("y") {
            println!("Not applied.");
            return Ok(());
        }
        return finish(ctx, vault, name, Some(&shown.sha256));
    }
    finish(ctx, vault, name, sha)
}

fn finish(
    ctx: &Ctx,
    vault: &std::path::Path,
    name: &str,
    sha: Option<&str>,
) -> Result<(), Failure> {
    let env = AgentEnv::from_process()?;
    let done = workflow::apply(vault, &ctx.store, &env, name, sha)?;
    if ctx.json {
        ok_json(json!({"workflow": done}));
        return Ok(());
    }
    println!(
        "Applied {name}: {}.",
        if done.agents_linked.is_empty() {
            "no agent took it".into()
        } else {
            done.agents_linked.join(", ")
        }
    );
    for s in &done.agents_skipped {
        println!("  {}", dimmed(&format!("{}: {}", s.agent, s.reason)));
    }
    Ok(())
}
