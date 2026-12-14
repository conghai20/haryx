//! A Notion database row's properties as the note's properties block (front matter), and back.
//!
//! Each line is `key: <JSON value>`, which is valid YAML that Obsidian reads. Text, number,
//! select, status, multi-select, date, checkbox, URL, email and phone go both ways; the rest
//! (formula, rollup, relation, people, files, created/edited by and time, unique id) is written to
//! the note and never sent back. The title is the note's file name, never a property line.

use serde_json::{Map as JsonMap, Value, json};

/// Property types the vault may change.
const EDITABLE: &[&str] = &[
    "rich_text",
    "number",
    "select",
    "status",
    "multi_select",
    "date",
    "checkbox",
    "url",
    "email",
    "phone_number",
];

/// The front matter of a row (`---\n…\n---\n`), from a page's `properties`, in name order.
pub fn front_matter(properties: &JsonMap<String, Value>) -> String {
    let mut lines: Vec<(String, String)> = properties
        .iter()
        .filter(|(_, p)| p["type"] != "title")
        .map(|(name, p)| (name.clone(), to_vault(p)))
        .collect();
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    if lines.is_empty() {
        return String::new();
    }
    let body: String = lines
        .iter()
        .map(|(k, v)| format!("{}: {v}\n", key(k)))
        .collect();
    format!("---\n{body}---\n")
}

/// `name` bare when YAML takes it bare, else JSON-quoted.
fn key(name: &str) -> String {
    let bare = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-'))
        && !name.starts_with([' ', '-'])
        && !name.ends_with(' ');
    if bare {
        name.to_owned()
    } else {
        Value::from(name).to_string()
    }
}

/// One property's value as a JSON literal.
fn to_vault(p: &Value) -> String {
    let kind = p["type"].as_str().unwrap_or_default();
    let v = &p[kind];
    let value = match kind {
        "rich_text" => Value::from(plain(v)),
        "number" | "checkbox" | "url" | "email" | "phone_number" => v.clone(),
        "select" | "status" => v.get("name").cloned().unwrap_or(Value::Null),
        "multi_select" => Value::Array(
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|o| o.get("name").cloned())
                .collect(),
        ),
        "date" => date_text(v),
        "formula" => {
            let inner = v["type"].as_str().unwrap_or_default();
            if inner == "date" {
                date_text(&v["date"])
            } else {
                v[inner].clone()
            }
        }
        "people" | "created_by" | "last_edited_by" => {
            let names = |u: &Value| u.get("name").cloned().unwrap_or(Value::Null);
            match v {
                Value::Array(list) => Value::Array(list.iter().map(names).collect()),
                one => names(one),
            }
        }
        "relation" => Value::Array(
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|o| o.get("id").cloned())
                .collect(),
        ),
        "files" => Value::Array(
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|o| o.get("name").cloned())
                .collect(),
        ),
        "rollup" => {
            let inner = v["type"].as_str().unwrap_or_default();
            v[inner].clone()
        }
        "unique_id" => match (v["prefix"].as_str(), &v["number"]) {
            (Some(p), n) if !n.is_null() => Value::from(format!("{p}-{n}")),
            (_, n) => n.clone(),
        },
        _ => v.clone(),
    };
    value.to_string()
}

fn plain(rich: &Value) -> String {
    rich.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["plain_text"].as_str().or(r["text"]["content"].as_str()))
        .collect()
}

/// `start`, or `start/end` for a range.
fn date_text(v: &Value) -> Value {
    match (v["start"].as_str(), v["end"].as_str()) {
        (Some(s), Some(e)) => Value::from(format!("{s}/{e}")),
        (Some(s), None) => Value::from(s),
        _ => Value::Null,
    }
}

/// Split a note into its front matter lines and its body.
pub fn split(text: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = text.strip_prefix("---\n") else {
        return (Vec::new(), text);
    };
    let Some(end) = rest
        .find("\n---\n")
        .map(|i| i + 1)
        .or_else(|| rest.starts_with("---\n").then_some(0))
    else {
        return (Vec::new(), text);
    };
    let lines = rest[..end]
        .lines()
        .filter_map(|l| {
            let (k, v) = split_line(l)?;
            Some((k, v.trim().to_owned()))
        })
        .collect();
    (lines, &rest[end + 4..])
}

fn split_line(line: &str) -> Option<(String, &str)> {
    if line.starts_with('"') {
        let mut de = serde_json::Deserializer::from_str(line).into_iter::<String>();
        let name = de.next()?.ok()?;
        let rest = line[de.byte_offset()..].trim_start().strip_prefix(':')?;
        return Some((name, rest));
    }
    let (k, v) = line.split_once(':')?;
    Some((k.trim().to_owned(), v))
}

/// The properties to send for a row's front matter, given the data source's `properties` schema.
/// Only editable types; a line that no longer parses as its type is left out (Notion keeps it).
pub fn to_notion(
    lines: &[(String, String)],
    schema: &JsonMap<String, Value>,
) -> JsonMap<String, Value> {
    lines
        .iter()
        .filter_map(|(name, raw)| {
            let kind = schema.get(name)?["type"].as_str()?;
            if !EDITABLE.contains(&kind) {
                return None;
            }
            let v: Value = serde_json::from_str(raw).unwrap_or_else(|_| Value::from(raw.as_str()));
            Some((name.clone(), json!({ kind: from_vault(kind, &v)? })))
        })
        .collect()
}

fn from_vault(kind: &str, v: &Value) -> Option<Value> {
    let text = |s: &str| json!([{"type": "text", "text": {"content": s}}]);
    Some(match (kind, v) {
        (_, Value::Null) if kind == "multi_select" || kind == "rich_text" => json!([]),
        (_, Value::Null) => Value::Null,
        ("rich_text", Value::String(s)) => text(s),
        ("rich_text", other) => text(&other.to_string()),
        ("number", Value::Number(_)) => v.clone(),
        ("number", Value::String(s)) => s.trim().parse::<f64>().ok().map(Value::from)?,
        ("checkbox", Value::Bool(_)) => v.clone(),
        ("checkbox", Value::String(s)) => Value::Bool(s.trim().eq_ignore_ascii_case("true")),
        ("select" | "status", Value::String(s)) => json!({"name": s}),
        ("multi_select", Value::Array(list)) => Value::Array(
            list.iter()
                .map(|n| json!({"name": n.as_str().map_or_else(|| n.to_string(), str::to_owned)}))
                .collect(),
        ),
        ("multi_select", Value::String(s)) => Value::Array(
            s.split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(|n| json!({"name": n}))
                .collect(),
        ),
        ("date", Value::String(s)) => match s.split_once('/') {
            Some((start, end)) => json!({"start": start, "end": end}),
            None => json!({"start": s}),
        },
        ("url" | "email" | "phone_number", Value::String(s)) => Value::from(s.as_str()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> JsonMap<String, Value> {
        serde_json::from_value(json!({
            "Name": {"type": "title", "title": [{"plain_text": "Dune"}]},
            "Notes": {"type": "rich_text", "rich_text": [{"plain_text": "a "}, {"plain_text": "b"}]},
            "Pages": {"type": "number", "number": 412},
            "Status": {"type": "status", "status": {"name": "Reading"}},
            "Tags": {"type": "multi_select", "multi_select": [{"name": "sf"}, {"name": "classic"}]},
            "Read": {"type": "date", "date": {"start": "2026-01-02", "end": "2026-01-09"}},
            "Owned": {"type": "checkbox", "checkbox": true},
            "Link": {"type": "url", "url": null},
            "Score": {"type": "formula", "formula": {"type": "number", "number": 4.5}},
            "By": {"type": "people", "people": [{"name": "Hai"}]},
            "Odd: key": {"type": "email", "email": "a@b.c"}
        }))
        .unwrap()
    }

    #[test]
    fn every_type_is_written_and_the_editable_ones_come_back() {
        let fm = front_matter(&row());
        assert_eq!(
            fm,
            "---\nBy: [\"Hai\"]\nLink: null\nNotes: \"a b\"\n\"Odd: key\": \"a@b.c\"\nOwned: true\n\
             Pages: 412\nRead: \"2026-01-02/2026-01-09\"\nScore: 4.5\nStatus: \"Reading\"\n\
             Tags: [\"sf\",\"classic\"]\n---\n"
        );
        let note = format!("{fm}body\n");
        let (lines, body) = split(&note);
        assert_eq!(body, "body\n");
        let sent = to_notion(&lines, &row());
        assert!(
            !sent.contains_key("By") && !sent.contains_key("Score") && !sent.contains_key("Name")
        );
        assert_eq!(sent["Pages"], json!({"number": 412}));
        assert_eq!(sent["Status"], json!({"status": {"name": "Reading"}}));
        assert_eq!(sent["Tags"]["multi_select"][1], json!({"name": "classic"}));
        assert_eq!(
            sent["Read"],
            json!({"date": {"start": "2026-01-02", "end": "2026-01-09"}})
        );
        assert_eq!(sent["Link"], json!({"url": null}));
        assert_eq!(sent["Odd: key"], json!({"email": "a@b.c"}));
        assert_eq!(sent["Notes"]["rich_text"][0]["text"]["content"], "a b");
    }

    #[test]
    fn hand_edits_in_plain_yaml_are_read() {
        let (lines, _) = split("---\nPages: 500\nTags: sf, new\nOwned: false\nStatus: Done\n---\n");
        let sent = to_notion(&lines, &row());
        assert_eq!(sent["Pages"], json!({"number": 500}));
        assert_eq!(sent["Tags"]["multi_select"][1], json!({"name": "new"}));
        assert_eq!(sent["Owned"], json!({"checkbox": false}));
        assert_eq!(sent["Status"], json!({"status": {"name": "Done"}}));
    }

    #[test]
    fn a_note_without_front_matter_is_all_body() {
        assert_eq!(split("# Hi\n"), (vec![], "# Hi\n"));
        assert_eq!(split("---\n---\nx"), (vec![], "x"));
        assert_eq!(front_matter(&JsonMap::new()), "");
    }
}
