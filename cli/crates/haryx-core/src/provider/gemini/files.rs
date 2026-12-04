//! Edits to Gemini CLI's own files: HaryX's block in `.gemini/.env`, and the auth type in
//! `.gemini/settings.json`. Pure text in, text out; the caller does the I/O.

use serde_json::{Map, Value};

use crate::{Error, Result};

const BEGIN: &str =
    "# haryx:begin (managed by HaryX; `haryx ai --provider gemini switch` rewrites it)";
const END: &str = "# haryx:end";
/// Prefix that finds the begin line even if its wording changes between versions.
const BEGIN_PREFIX: &str = "# haryx:begin";

/// `existing` with HaryX's block replaced by `vars` (appended when there was none). No `vars`
/// removes the block. Every line outside the block is kept as it was. A begin line with no end
/// line is refused: guessing where the block stops could drop the user's own lines.
pub fn with_env_block(existing: &str, vars: &[(String, String)]) -> Result<String> {
    let mut kept: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in existing.lines() {
        if line.trim_start().starts_with(BEGIN_PREFIX) {
            inside = true;
        } else if inside && line.trim() == END {
            inside = false;
        } else if !inside {
            kept.push(line);
        }
    }
    if inside {
        return Err(Error::Config(format!(
            "its `{BEGIN_PREFIX}` line has no `{END}` line after it; fix or delete HaryX's lines \
             by hand, then try again"
        )));
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    let mut out = kept.join("\n");
    if !vars.is_empty() {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(BEGIN);
        for (name, value) in vars {
            out.push('\n');
            out.push_str(&format!("{name}={value}"));
        }
        out.push('\n');
        out.push_str(END);
    }
    if !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

/// `settings` (the text of a `settings.json`, empty for none) with `security.auth.selectedType`
/// set to `auth_type`. Every other setting is kept. Fails on text that is not a JSON object, so a
/// file with comments is never rewritten without them.
pub fn with_auth_type(settings: &str, auth_type: &str) -> Result<String> {
    let mut root: Map<String, Value> = if settings.trim().is_empty() {
        Map::new()
    } else {
        match serde_json::from_str(settings) {
            Ok(Value::Object(map)) => map,
            _ => {
                return Err(Error::Config(
                    "settings.json is not plain JSON (comments?), so HaryX leaves it alone".into(),
                ));
            }
        }
    };
    let security = object_at(&mut root, "security");
    let auth = object_at(security, "auth");
    auth.insert("selectedType".into(), Value::String(auth_type.into()));
    let mut text = serde_json::to_string_pretty(&Value::Object(root))?;
    text.push('\n');
    Ok(text)
}

/// The object under `key`, replacing a non-object value there.
fn object_at<'a>(map: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    let slot = map.entry(key).or_insert_with(|| Value::Object(Map::new()));
    if !slot.is_object() {
        *slot = Value::Object(Map::new());
    }
    slot.as_object_mut().expect("just made an object")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn appends_a_block_and_keeps_the_users_lines() {
        let out = with_env_block("DEBUG=1\n# mine\n", &vars(&[("GEMINI_API_KEY", "k1")])).unwrap();
        assert!(out.starts_with("DEBUG=1\n# mine\n\n# haryx:begin"));
        assert!(out.contains("\nGEMINI_API_KEY=k1\n# haryx:end\n"));
    }

    #[test]
    fn replaces_the_block_in_place_of_appending_a_second() {
        let first = with_env_block("A=1\n", &vars(&[("GEMINI_API_KEY", "k1")])).unwrap();
        let second =
            with_env_block(&format!("{first}B=2\n"), &vars(&[("GEMINI_API_KEY", "k2")])).unwrap();
        assert_eq!(second.matches(BEGIN_PREFIX).count(), 1);
        assert!(second.contains("GEMINI_API_KEY=k2") && !second.contains("k1"));
        assert!(second.contains("A=1") && second.contains("B=2"));
    }

    #[test]
    fn no_vars_removes_the_block_only() {
        let with = with_env_block("A=1\n", &vars(&[("GEMINI_API_KEY", "k1")])).unwrap();
        assert_eq!(with_env_block(&with, &[]).unwrap(), "A=1\n");
        assert_eq!(with_env_block("", &[]).unwrap(), "");
    }

    #[test]
    fn a_block_with_no_end_is_refused_and_nothing_after_it_is_lost() {
        let broken = "A=1\n# haryx:begin\nGEMINI_API_KEY=k1\nMY_OWN=2\n";
        assert!(with_env_block(broken, &vars(&[("GEMINI_API_KEY", "k2")])).is_err());
        assert!(with_env_block(broken, &[]).is_err());
    }

    #[test]
    fn sets_the_auth_type_and_keeps_other_settings() {
        let out = with_auth_type(
            r#"{"theme":"Dracula","security":{"auth":{"selectedType":"oauth-personal"},"x":1}}"#,
            "gemini-api-key",
        )
        .unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["theme"], "Dracula");
        assert_eq!(v["security"]["x"], 1);
        assert_eq!(v["security"]["auth"]["selectedType"], "gemini-api-key");
        let fresh: Value = serde_json::from_str(&with_auth_type("", "vertex-ai").unwrap()).unwrap();
        assert_eq!(fresh["security"]["auth"]["selectedType"], "vertex-ai");
    }

    #[test]
    fn refuses_settings_it_cannot_round_trip() {
        assert!(with_auth_type("// comment\n{}", "vertex-ai").is_err());
        assert!(with_auth_type("[1]", "vertex-ai").is_err());
    }
}
