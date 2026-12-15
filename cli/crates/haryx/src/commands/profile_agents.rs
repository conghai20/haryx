//! `haryx ai profile agents`: what every coding agent on this machine can use. Text for people, JSON
//! (`--json`) for the apps; the shape is `packages/contracts/haryx/agent-inventory.json`.

use haryx_core::agents::compare::{self, Against};
use haryx_core::agents::{self, AgentEnv, AgentId, Entry, Inventory, Item, Kind, Status};
use haryx_core::printer::{accent, bolded, dimmed, muted, reddened, warning, yellowed};
use haryx_core::profile::ProfileEnv;
use serde_json::{Value, json};

use super::CommandError;
use super::accounts::fail;
use super::profile_view::print_json;

/// What `profile agents` was asked for.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AgentsQuery {
    /// Only these agents; empty means all.
    pub agents: Vec<AgentId>,
    pub kind: Option<Kind>,
    /// Only items some agent lacks or holds a different copy of.
    pub gaps: bool,
    /// Compare with this saved profile.
    pub against: Option<String>,
    pub json: bool,
}

pub fn run(env: &ProfileEnv, query: &AgentsQuery) -> Result<(), CommandError> {
    let agent_env = AgentEnv::from_process().map_err(fail)?;
    let full = agents::read(&agent_env);
    let against = query
        .against
        .as_deref()
        .map(|name| compare::against(env, name, &full))
        .transpose()
        .map_err(fail)?
        .map(|a| Against {
            items: a
                .items
                .into_iter()
                .filter(|c| query.kind.is_none_or(|k| c.kind == k))
                .filter(|c| query.agents.is_empty() || query.agents.contains(&c.agent))
                .collect(),
            ..a
        });
    let inventory = narrow(full, query);
    if query.json {
        let mut result = to_json(&inventory, against.as_ref());
        for (index, item) in inventory.items.iter().enumerate() {
            if let Some(hint) = super::profile_skill::hint(&agent_env, item) {
                result["items"][index]["sourceHint"] = json!(hint);
            }
        }
        print_json(&result);
    } else {
        print_text(&inventory, against.as_ref());
    }
    Ok(())
}

/// Apply `--agent`, `--kind` and `--gaps`.
fn narrow(inv: Inventory, query: &AgentsQuery) -> Inventory {
    let wanted = |a: AgentId| query.agents.is_empty() || query.agents.contains(&a);
    // A gap is judged against every installed agent, before the columns are narrowed: with
    // `--agent codex --gaps`, the rows Codex lacks or holds a different copy of.
    let asked: Vec<AgentId> = inv.installed().into_iter().filter(|a| wanted(*a)).collect();
    let agents: Vec<_> = inv.agents.into_iter().filter(|a| wanted(a.id)).collect();
    let items = inv
        .items
        .into_iter()
        .filter(|i| query.kind.is_none_or(|k| i.kind == k))
        .filter(|i| !query.gaps || i.has_gap(&asked))
        .map(|i| Item {
            agents: i.agents.into_iter().filter(|e| wanted(e.agent)).collect(),
            shadowed: i.shadowed.into_iter().filter(|s| wanted(s.agent)).collect(),
            ..i
        })
        .filter(|i| !i.agents.is_empty() || query.gaps)
        .collect();
    Inventory {
        agents,
        not_installed: inv.not_installed,
        items,
    }
}

pub fn to_json(inv: &Inventory, against: Option<&Against>) -> Value {
    json!({
        "schemaVersion": 1,
        "agents": inv.agents.iter().map(|a| json!({
            "id": a.id.as_str(),
            "name": a.id.name(),
            "home": a.home,
            "error": a.error,
        })).collect::<Vec<_>>(),
        "notInstalled": inv.not_installed.iter().map(|a| a.as_str()).collect::<Vec<_>>(),
        "items": inv.items.iter().map(item_json).collect::<Vec<_>>(),
        "against": against.map(|a| json!({
            "profile": a.profile,
            "covers": a.covers.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
            "items": a.items.iter().map(|c| json!({
                "kind": c.kind.as_str(),
                "name": c.name,
                "agent": c.agent.as_str(),
                "state": c.standing.as_str(),
            })).collect::<Vec<_>>(),
        })),
    })
}

fn item_json(item: &Item) -> Value {
    let mut value = json!({
        "kind": item.kind.as_str(),
        "name": item.name,
        "origin": item.origin,
        "agents": item.agents.iter().map(entry_json).collect::<Vec<_>>(),
        "shadowed": item.shadowed.iter().map(|s| json!({
            "agent": s.agent.as_str(),
            "source": s.source,
        })).collect::<Vec<_>>(),
    });
    if let Some(line) = super::profile_skill::line(item) {
        value["install"] = json!(line);
    }
    value
}

fn entry_json(e: &Entry) -> Value {
    json!({
        "agent": e.agent.as_str(),
        "source": e.source,
        "via": e.via,
        "hash": e.hash,
        "status": e.status.as_str(),
        "enabled": e.enabled,
        "mcp": e.mcp.as_ref().map(|m| json!({
            "transport": m.transport,
            "command": m.command,
            "host": m.host,
            "envKeys": m.env_keys,
        })),
        // A skill folder's size and newest file, so a person can tell which different copy is newer.
        "bytes": e.stats.map(|s| s.bytes),
        "modified": e.stats.and_then(|s| s.modified).and_then(|t| jiff::Timestamp::from_second(t).ok()).map(|t| t.to_string()),
    })
}

fn kind_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Skill => "Skills",
        Kind::Mcp => "MCP servers",
        Kind::Plugin => "Plugins",
    }
}

/// One column per installed agent (numbered in the legend), then the item's name.
fn print_text(inv: &Inventory, against: Option<&Against>) {
    if inv.agents.is_empty() {
        println!("No coding agent found on this machine.");
        return;
    }
    let installed = inv.installed();
    let legend: Vec<String> = inv
        .agents
        .iter()
        .enumerate()
        .map(|(n, a)| format!("{} {}", n + 1, a.id.name()))
        .collect();
    println!("{}", bolded("Agents on this machine"));
    println!("  {}", legend.join("   "));
    for a in inv.agents.iter().filter(|a| a.error.is_some()) {
        warning(&format!(
            "{}: {}",
            a.id.name(),
            a.error.as_deref().unwrap_or("")
        ));
    }
    if !inv.not_installed.is_empty() {
        let names: Vec<&str> = inv.not_installed.iter().map(|a| a.name()).collect();
        println!(
            "  {}",
            muted(&format!("Not installed: {}", names.join(", ")))
        );
    }
    for kind in Kind::ALL {
        let items: Vec<&Item> = inv.items.iter().filter(|i| i.kind == kind).collect();
        if items.is_empty() {
            continue;
        }
        println!(
            "\n{} {}",
            accent(kind_title(kind)),
            muted(&format!("({})", items.len()))
        );
        let header: String = (1..=installed.len()).map(|n| format!("{n} ")).collect();
        println!("  {}", dimmed(&header));
        for item in items {
            println!("  {}{}", cells(item, &installed), describe(item));
        }
    }
    println!(
        "\n{}",
        muted("✓ uses it   · does not have it   ≠ different copy   ! broken or holds a secret")
    );
    if let Some(a) = against {
        print_against(a);
    }
}

fn cells(item: &Item, installed: &[AgentId]) -> String {
    installed
        .iter()
        .map(|agent| match item.entry(*agent) {
            None => format!("{} ", dimmed("·")),
            Some(e) if e.status != Status::Ok => format!("{} ", reddened("!")),
            Some(e) if item.differs(e) => format!("{} ", yellowed("≠")),
            Some(_) => "✓ ".to_owned(),
        })
        .collect()
}

fn describe(item: &Item) -> String {
    let mut notes = Vec::new();
    if let Some(origin) = &item.origin {
        notes.push(super::profile_skill::line(item).unwrap_or_else(|| origin.clone()));
    }
    if let Some(m) = item.agents.iter().find_map(|e| e.mcp.as_ref()) {
        notes.push(match (&m.command, &m.host) {
            (_, Some(host)) => format!("{} {host}", m.transport),
            (Some(cmd), None) => format!("{} {cmd}", m.transport),
            (None, None) => m.transport.to_owned(),
        });
    }
    if item.agents.iter().any(|e| e.enabled == Some(false)) {
        notes.push("off".into());
    }
    if notes.is_empty() {
        item.name.clone()
    } else {
        format!("{}  {}", item.name, muted(&notes.join(" · ")))
    }
}

fn print_against(a: &Against) {
    let covers: Vec<&str> = a.covers.iter().map(|c| c.name()).collect();
    println!(
        "\n{} {}",
        bolded(&format!("Compared with profile '{}'", a.profile)),
        muted(&format!("({})", covers.join(", ")))
    );
    let changed: Vec<_> = a
        .items
        .iter()
        .filter(|c| c.standing != compare::Standing::Same)
        .collect();
    if changed.is_empty() {
        println!("  {}", muted("Same skills, MCP servers and plugins."));
        return;
    }
    for c in changed {
        let label = match c.standing {
            compare::Standing::OnlyHere => "only here",
            compare::Standing::OnlyThere => "only in the profile",
            compare::Standing::Differs => "differs",
            compare::Standing::Same => "same",
        };
        println!(
            "  {} {} ({})  {}",
            c.kind.as_str(),
            c.name,
            c.agent.name(),
            muted(label)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haryx_core::agents::{AgentReport, FolderStats, McpInfo};

    fn entry(agent: AgentId, hash: &str) -> Entry {
        Entry {
            agent,
            source: "~/.agents/skills/x".into(),
            via: "shared".into(),
            hash: Some(hash.into()),
            status: Status::Ok,
            enabled: None,
            mcp: None,
            stats: None,
        }
    }

    fn inventory() -> Inventory {
        let report = |id| AgentReport {
            id,
            home: "~".into(),
            error: None,
        };
        Inventory {
            agents: vec![report(AgentId::ClaudeCode), report(AgentId::Codex)],
            not_installed: vec![AgentId::Cursor],
            items: vec![
                Item {
                    kind: Kind::Skill,
                    name: "both".into(),
                    origin: Some("owner/repo".into()),
                    agents: vec![
                        Entry {
                            stats: Some(FolderStats {
                                bytes: 2048,
                                modified: Some(1_765_270_800),
                            }),
                            ..entry(AgentId::ClaudeCode, "a")
                        },
                        entry(AgentId::Codex, "a"),
                    ],
                    shadowed: vec![],
                },
                Item {
                    kind: Kind::Mcp,
                    name: "only-claude".into(),
                    origin: None,
                    agents: vec![Entry {
                        mcp: Some(McpInfo {
                            transport: "http",
                            command: None,
                            host: Some("h.dev".into()),
                            env_keys: vec!["TOKEN".into()],
                        }),
                        ..entry(AgentId::ClaudeCode, "b")
                    }],
                    shadowed: vec![],
                },
            ],
        }
    }

    #[test]
    fn gaps_keeps_only_items_an_agent_lacks() {
        let query = AgentsQuery {
            gaps: true,
            ..Default::default()
        };
        let names: Vec<String> = narrow(inventory(), &query)
            .items
            .into_iter()
            .map(|i| i.name)
            .collect();
        assert_eq!(names, vec!["only-claude"]);
    }

    #[test]
    fn gaps_for_one_agent_are_what_that_agent_lacks() {
        let query = AgentsQuery {
            agents: vec![AgentId::Codex],
            gaps: true,
            ..Default::default()
        };
        let inv = narrow(inventory(), &query);
        let names: Vec<&str> = inv.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["only-claude"]);
        assert!(inv.items[0].agents.is_empty(), "Codex has no copy of it");
    }

    #[test]
    fn agent_and_kind_filters_narrow_columns_and_rows() {
        let query = AgentsQuery {
            agents: vec![AgentId::Codex],
            kind: Some(Kind::Skill),
            ..Default::default()
        };
        let inv = narrow(inventory(), &query);
        assert_eq!(inv.installed(), vec![AgentId::Codex]);
        assert_eq!(inv.items.len(), 1);
        assert_eq!(inv.items[0].agents.len(), 1);
    }

    #[test]
    fn json_matches_the_contract_shape() {
        let v = to_json(&inventory(), None);
        assert_eq!(v["schemaVersion"], 1);
        assert_eq!(v["agents"][0]["id"], "claude-code");
        assert_eq!(v["notInstalled"][0], "cursor");
        let mcp = &v["items"][1]["agents"][0]["mcp"];
        assert_eq!(mcp["envKeys"][0], "TOKEN");
        assert_eq!(mcp["host"], "h.dev");
        assert!(
            v["items"][1]["agents"][0]["modified"].is_null(),
            "a server has no folder stats"
        );
        let skill = &v["items"][0]["agents"][0];
        assert_eq!(skill["bytes"], 2048);
        assert_eq!(skill["modified"], "2025-12-09T09:00:00Z");
        assert!(v["against"].is_null());
    }

    /// Every key the contract fixture uses is one this command writes.
    #[test]
    fn contract_fixture_keys_are_written() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../../packages/contracts/haryx/agent-inventory.json"
        ))
        .unwrap();
        let ours = to_json(&inventory(), None);
        let keys = |v: &Value| -> Vec<String> {
            v.as_object().unwrap().keys().cloned().collect::<Vec<_>>()
        };
        assert_eq!(keys(&fixture), keys(&ours));
        assert_eq!(keys(&fixture["agents"][0]), keys(&ours["agents"][0]));
        let mut expected = keys(&fixture["items"][0]);
        let mut actual = keys(&ours["items"][0]);
        expected.sort();
        actual.sort();
        assert_eq!(expected, actual);
        assert_eq!(
            ours["items"][0]["install"],
            "npx skills add owner/repo --skill both -g -y"
        );
        assert!(ours["items"][1].get("install").is_none());
        assert_eq!(
            keys(&fixture["items"][3]["agents"][0]),
            keys(&ours["items"][1]["agents"][0])
        );
        assert_eq!(
            keys(&fixture["items"][3]["agents"][0]["mcp"]),
            keys(&ours["items"][1]["agents"][0]["mcp"])
        );
    }
}
