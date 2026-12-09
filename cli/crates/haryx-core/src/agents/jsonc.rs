//! JSON with comments and trailing commas, as VS Code, Copilot and OpenCode write it.

use serde_json::Value;

/// Parse `text`, allowing `//` and `/* */` comments and a trailing comma before `}` or `]`.
pub(crate) fn parse(text: &str) -> serde_json::Result<Value> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(&strip(text))
}

/// `text` with comments removed (newlines kept, so error positions stay right) and trailing commas
/// dropped. Text inside strings is left alone.
fn strip(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if in_string {
            out.push(c);
            if c == '\\' {
                if let Some(n) = next {
                    out.push(n);
                    i += 1;
                }
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match (c, next) {
            ('"', _) => {
                in_string = true;
                out.push(c);
                i += 1;
            }
            ('/', Some('/')) => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ('/', Some('*')) => {
                i += 2;
                while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                    if chars[i] == '\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
                i += 2;
            }
            (',', _) if closes_next(&chars[i + 1..]) => i += 1,
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The next significant character, skipping whitespace and comments, is `}` or `]`.
fn closes_next(rest: &[char]) -> bool {
    let mut i = 0;
    while i < rest.len() {
        match (rest[i], rest.get(i + 1)) {
            (c, _) if c.is_whitespace() => i += 1,
            ('/', Some('/')) => {
                while i < rest.len() && rest[i] != '\n' {
                    i += 1;
                }
            }
            ('/', Some('*')) => {
                i += 2;
                while i < rest.len() && !(rest[i] == '*' && rest.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            (c, _) => return c == '}' || c == ']',
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_comments_and_trailing_commas() {
        let text = "// managed\n{\n  \"a\": \"x//y\", /* note */\n  \"b\": [1, 2,],\n}\n";
        let v = parse(text).unwrap();
        assert_eq!(v["a"], "x//y");
        assert_eq!(v["b"], serde_json::json!([1, 2]));
    }

    #[test]
    fn keeps_escaped_quotes_inside_strings() {
        let v = parse(r#"{"a": "say \"hi\" // not a comment"}"#).unwrap();
        assert_eq!(v["a"], "say \"hi\" // not a comment");
    }

    #[test]
    fn a_byte_order_mark_is_skipped() {
        assert_eq!(parse("\u{feff}{\"a\": 1}").unwrap()["a"], 1);
    }

    #[test]
    fn plain_json_is_unchanged() {
        let v = parse(r#"{"mcpServers": {"x": {"command": "npx"}}}"#).unwrap();
        assert_eq!(v["mcpServers"]["x"]["command"], "npx");
    }
}
