//! Notion's Markdown back into what Obsidian wrote. Notion's Markdown API escapes Obsidian syntax
//! it does not know (`[[link]]` comes back `\[\[link\]\]`) and returns emphasis as HTML
//! (`*a*` as `<i>a</i>`). Without undoing that, every note sent to Notion and read back would
//! change in the vault and lose its links. Only these known, lossless rewrites are undone; code
//! (fenced or inline) is left exactly as Notion returned it.

/// Notion's returned Markdown with Obsidian's syntax restored, and without the `<page>` and
/// `<database>` tags Notion writes for child pages (the vault has them as notes and folders).
pub fn restore(markdown: &str) -> String {
    restore_syntax(&strip_children(markdown))
}

/// Drop `<page …>title</page>` and `<database …>title</database>` blocks (one or more lines).
fn strip_children(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut skipping: Option<&str> = None;
    for line in markdown.split_inclusive('\n') {
        let t = line.trim();
        if let Some(end) = skipping {
            if t.ends_with(end) {
                skipping = None;
            }
            continue;
        }
        let tag = ["page", "database"]
            .into_iter()
            .find(|tag| t.starts_with(&format!("<{tag} ")) || t == format!("<{tag}>"));
        if let Some(tag) = tag {
            let end = if tag == "page" {
                "</page>"
            } else {
                "</database>"
            };
            if !t.ends_with(end) {
                skipping = Some(end);
            }
            continue;
        }
        out.push_str(line);
    }
    // Blank lines left where the tags were: at most one in a row, none at the ends.
    let mut tidy = String::with_capacity(out.len());
    let mut blank = 0;
    for line in out.trim_matches('\n').split_inclusive('\n') {
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        tidy.push_str(line);
    }
    if !tidy.is_empty() && !tidy.ends_with('\n') {
        tidy.push('\n');
    }
    tidy
}

fn restore_syntax(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut fenced = false;
    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            out.push_str(line);
            continue;
        }
        if fenced {
            out.push_str(line);
        } else {
            out.push_str(&restore_line(line));
        }
    }
    out
}

/// One line outside fences: rewrite the parts outside inline code spans.
fn restore_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for (i, part) in line.split('`').enumerate() {
        if i > 0 {
            out.push('`');
        }
        // Odd parts are inside an inline code span.
        if i % 2 == 1 {
            out.push_str(part);
        } else {
            out.push_str(&restore_text(part));
        }
    }
    out
}

const PAIRS: &[(&str, &str)] = &[
    ("\\[\\[", "[["),
    ("\\]\\]", "]]"),
    ("<i>", "*"),
    ("</i>", "*"),
    ("<em>", "*"),
    ("</em>", "*"),
    ("<b>", "**"),
    ("</b>", "**"),
    ("<strong>", "**"),
    ("</strong>", "**"),
    ("<code>", "`"),
    ("</code>", "`"),
    ("<s>", "~~"),
    ("</s>", "~~"),
    ("<del>", "~~"),
    ("</del>", "~~"),
];

fn restore_text(text: &str) -> String {
    let mut s = text.to_owned();
    for (from, to) in PAIRS {
        if s.contains(from) {
            s = s.replace(from, to);
        }
    }
    // Obsidian embeds and highlights: `!\[\[x\]\]` is covered above; `\=\=x\=\=` is not.
    s.replace("\\=\\=", "==")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undoes_what_notion_did_to_the_welcome_note() {
        let from_notion = "This is your new <i>vault</i>.\n\nMake a note of something, \\[\\[create a link\\]\\], or try [the Importer](https://help.obsidian.md/Plugins/Importer)!\n";
        assert_eq!(
            restore(from_notion),
            "This is your new *vault*.\n\nMake a note of something, [[create a link]], or try [the Importer](https://help.obsidian.md/Plugins/Importer)!\n"
        );
    }

    #[test]
    fn leaves_code_and_plain_text_alone() {
        let text = "Use `<i>x</i>` and `\\[\\[` here.\n```\n<b>raw</b> \\[\\[a\\]\\]\n```\nplain [link](u) and ![[pic.png]]\n";
        assert_eq!(restore(text), text);
    }

    #[test]
    fn inline_code_comes_back_as_backticks() {
        assert_eq!(
            restore("- **How:** <code>[0.0, 2.1]</code> and <code>ada-002</code>\n"),
            "- **How:** `[0.0, 2.1]` and `ada-002`\n"
        );
    }

    #[test]
    fn drops_child_page_tags() {
        let from_notion = "<page url=\"https://app.notion.com/p/abc\">\nCertification\n</page>\n";
        assert_eq!(restore(from_notion), "");
        assert_eq!(
            restore(
                "Intro\n\n<page url=\"u\">A</page>\n\n<database url=\"d\">\nBooks\n</database>\n\nEnd\n"
            ),
            "Intro\n\nEnd\n"
        );
    }

    #[test]
    fn embeds_bold_and_highlights() {
        assert_eq!(
            restore("!\\[\\[Plan.png\\]\\] <b>big</b> <s>old</s> \\=\\=mark\\=\\=\n"),
            "![[Plan.png]] **big** ~~old~~ ==mark==\n"
        );
    }
}
