//! `haryx ai accounts`: every provider's accounts at once, read in parallel and mapped into one
//! shape by [`haryx_core::provider::feed`]. Each provider takes the same look its own `list` takes
//! (Codex repairs and auto-switches, Antigravity puts back a set-aside sign-in).

use haryx_core::provider::Provider;
use haryx_core::provider::antigravity::AntigravityStore;
use haryx_core::provider::codex::CodexStore;
use haryx_core::provider::feed::{self, Read};
use haryx_core::provider::gemini::GeminiStore;
use haryx_core::switcher::Switcher;
use serde_json::Value;

use super::profile_view::print_json;
use super::{CommandError, antigravity, codex, gemini, guard, swap};

pub fn run(only: &[Provider], json: bool, debug: bool) -> Result<(), CommandError> {
    guard::refuse_root()?;
    let providers = if only.is_empty() {
        Provider::ALL.to_vec()
    } else {
        only.to_vec()
    };
    let now = jiff::Timestamp::now().as_second();
    let reads: Vec<Read> = std::thread::scope(|s| {
        let handles: Vec<_> = providers
            .iter()
            .map(|&p| (p, s.spawn(move || read(p, now, debug))))
            .collect();
        handles
            .into_iter()
            .map(|(provider, h)| {
                h.join().unwrap_or_else(|_| Read {
                    provider,
                    list: Err("reading its accounts crashed".into()),
                    usage: None,
                })
            })
            .collect()
    });
    let payload = feed::build(&reads);
    if json {
        print_json(&payload);
    } else {
        print_text(&payload);
    }
    Ok(())
}

fn message(e: CommandError) -> String {
    if e.message.is_empty() {
        "could not read its accounts".into()
    } else {
        e.message
    }
}

fn read(provider: Provider, now: i64, debug: bool) -> Read {
    let mut usage = None;
    let list = match provider {
        Provider::Claude => Switcher::from_process(debug)
            .map_err(|e| e.to_string())
            .and_then(|s| {
                s.list_accounts(false, true, None)
                    .ok_or_else(|| "no account list".to_owned())
            }),
        Provider::Gemini => GeminiStore::from_process()
            .map_err(|e| e.to_string())
            .and_then(|store| gemini::list_payload(&store).map_err(message)),
        Provider::Antigravity => AntigravityStore::from_process()
            .map_err(|e| e.to_string())
            .and_then(|store| {
                let list = antigravity::list_payload(&store).map_err(message)?;
                usage = antigravity::usage_payload(&store).ok();
                Ok(list)
            }),
        Provider::Codex => CodexStore::from_process()
            .map_err(|e| e.to_string())
            .and_then(|store| codex::list_payload(&store, now).map_err(message)),
        Provider::Grok | Provider::Copilot | Provider::Zed | Provider::Kiro => {
            swap::list_payload(provider)
        }
    };
    Read {
        provider,
        list,
        usage,
    }
}

fn print_text(payload: &Value) {
    let accounts = payload["accounts"].as_array().cloned().unwrap_or_default();
    for p in payload["providers"].as_array().into_iter().flatten() {
        let id = p["id"].as_str().unwrap_or_default();
        let name = p["name"].as_str().unwrap_or(id);
        if let Some(err) = p["error"]["message"].as_str() {
            println!("{name}: {err}");
            continue;
        }
        let mine: Vec<&Value> = accounts.iter().filter(|a| a["provider"] == id).collect();
        if mine.is_empty() {
            continue;
        }
        println!("{name}");
        for a in mine {
            let mark = if a["active"] == true { "*" } else { " " };
            let windows: Vec<String> = a["windows"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|w| {
                    Some(format!(
                        "{} {:.0}%",
                        w["label"].as_str()?,
                        w["pct"].as_f64()?
                    ))
                })
                .collect();
            println!(
                "{mark} {:>2} {:<28} {}",
                a["num"],
                a["label"].as_str().unwrap_or_default(),
                windows.join("  ")
            );
        }
    }
}
