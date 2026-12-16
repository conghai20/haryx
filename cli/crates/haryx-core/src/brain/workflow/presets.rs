//! Workflows HaryX ships, written into the vault by `haryx brain workflow add <preset>`. Each is
//! generic: it finds the vault's own folders and templates instead of naming any.

pub struct Preset {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub text: &'static str,
}

pub const PRESETS: &[Preset] = &[READING_SYNTHESIS];

pub fn find(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name == name)
}

const READING_SYNTHESIS: Preset = Preset {
    name: "reading-synthesis",
    title: "Reading synthesis",
    description: "Decide whether an article is worth keeping, compare it with the vault, and merge \
                  several articles into knowledge notes.",
    text: r#"---
name: reading-synthesis
description: Use when the user shares an article, blog post or link to save in their second brain, or asks for a synthesis of what they have read recently (for example "save this", "synthesize this week").
---

# Reading synthesis

A workflow for the user's second brain (see the `second-brain` skill: find the vault with
`haryx brain status --json`, and follow its rules).

Before anything else, learn how this vault is organised: read its index note (such as `Home.md`),
its `_templates/` folder, and the `type` and `status` properties its notes already use. Find where
it keeps **source notes** (articles, books, papers you read) and **knowledge notes** (concepts,
evergreen notes). Use those folders, templates and property values. Only when the vault has none,
put new notes in `inbox/`.

Write in the language the user writes to you in.

## A. The user shares an article or a link

1. **Worth keeping?** Read the whole article. If you only have a link and cannot read the page
   (paywall, sign-in), ask the user to paste the text. Search the vault for what it already says on
   the subject. Then decide **keep** or **skip**, with one sentence of reasons. Keep it when it:
   - touches an area the vault already covers or the user is working on;
   - adds something the vault does not have;
   - has substance: experience, data, trade-offs, not a listicle or an advertisement.

   On **skip**, write nothing; tell the user why in that one sentence and stop.
2. **The problem.** In one sentence, the problem the article addresses, and its domain.
3. **What is new.** Under "New compared with the vault", each point the vault lacks, with a
   `[[link]]` to the note it extends. Then a short "Already known" list.
4. **Contradictions.** Under "Contradicts", each place where the article disagrees with the vault:
   "The article says X; [[note]] says Y". List those notes in a `conflicts` property.
5. **Connections.** Link the knowledge notes it relates to. A concept the vault lacks is listed as
   *proposed*; do not create it.

Write **one new source note** with the vault's source template (or the headings above when it has
none), recording the link, author and date when known, marked as not yet reviewed with the vault's
own status value. Do not edit any existing note: Obsidian's backlinks show the links from both
sides. Tell the user the verdict, the note's name and the contradictions found.

## B. Synthesis session (when the user asks, weekly or for a period)

6. **Merge into knowledge.** Gather the source notes not yet reviewed (or those of the period the
   user names). Group them by problem and by knowledge note. Where two or more sources meet:
   - propose a new knowledge note, or additions to an existing one (how it works, trade-offs, when
     not to use it, its sources);
   - say how each contradiction resolves, or that it stays open.

   Write **one synthesis note** for the period, with the vault's conventions, listing each proposal
   and linking every source. Then ask the user which proposals to apply. Only for those the user
   accepts, edit or create the knowledge notes and mark the merged source notes as reviewed.
"#,
};
