# Plan: share skills and MCP servers between coding agents, and across machines

Status: **built 2026-12-09, not merged**, branch `feat/agent-share` (worktree `../haryx-agent-share`).
Tasks 1–8 done (one commit each, plus a fix: `share --json` keeps exit 0 so the apps can offer Undo).
Task 9: checks green on all three surfaces; independent review done and its findings fixed (see
Lessons); macOS seen on screen (side panel Add to …, the column menu, the preview sheet for a skill
link and for an MCP server that holds a secret; previews only, nothing applied on the owner's
machine). Not yet seen: an apply and Undo from the app on a real setup, Windows on a Windows machine. Branch
`feat/agent-share` (worktree `../haryx-agent-share`), on top of `feat/agent-inventory` (PR #50),
which it needs.

Part 2 of [agent-inventory-plan.md](agent-inventory-plan.md). Part 1 shows what every agent can
use. Part 2 lets the user fix what it shows: give an agent a skill or MCP server another agent has,
replace a different copy, and carry every agent's setup in a profile so two machines compare and
apply across every agent, not only Claude Code.

## Owner's decisions (2026-12-09)

| Question | Decision |
|---|---|
| How a skill reaches another agent | **Symlink** to the one real folder (on Windows a directory junction, `fsutil::make_dir_link`, which needs no privilege). Where a link cannot be made (a FAT or network volume) it is **copied**, and the preview says so |
| An MCP server with secret values | **Copied as is**, so it works at once, also in desktop apps that do not see the shell's variables. The preview names each such server and the file its secret will be written to |
| The target already has a different copy | **May be replaced, asked per item**: replacements are listed separately and unticked until the user ticks them |
| Other agents across machines | **In this part**: a profile carries every agent's skills and MCP servers; Compare and Apply cover every agent |
| Plugins | Not shared (they cannot move between agents); unchanged from part 1 |

Defaults I chose (say if any is wrong):

- Every write is previewed first and needs a confirmation; every run is one backup, undone with the
  existing `haryx ai profile rollback`.
- A skill that comes from a plugin or is built in is never linked (it changes with the plugin's
  version); the preview says "comes from plugin X" and skips it.
- A file with comments that HaryX would lose (JSONC in Copilot or VS Code) is never rewritten; the
  preview shows the block to paste by hand instead.

## The user-facing flow

**On one machine.** In the This machine table, the user selects a row. The side panel lists each
agent; for an agent that lacks the item there is **Add to Codex**, for one with a different copy
**Replace Codex's copy**. Each agent column's header has a menu, **Copy what Antigravity lacks…**.
Either opens a preview sheet:

- one line per action: *link* `archify` → `~/.gemini/config/skills/archify`; *add* MCP `github` to
  `~/.codex/config.toml`; *replace* `review` in `~/.codex/skills`;
- a flag on lines that write a secret ("holds a secret: written to `~/.codex/config.toml`");
- skipped lines with their reason (from a plugin; the target cannot express SSE; the file has
  comments, with the block to paste);
- replacements unticked.

**Apply** writes, reloads the table, and shows a banner "Shared 12 items · Undo". **Undo** restores
the backup. On failure the banner says which item failed and that the earlier ones were kept; Undo
still restores them all.

**Across machines.** Saving, exporting or pushing a profile now also takes the other agents' skills
and MCP servers (category **Other agents**, `other-agents`, on by default). On the second machine, **Compare with**
that profile fills every agent's column, not only Claude Code's. **Apply** on a profile shows the
same preview, now with the other agents' lines. A skill arriving from another machine is copied
(there is no folder to link to yet) into the agent's own folder, or into `~/.agents/skills` when it
came from there.

## The contracts, written once

### `haryx ai profile agents share` → `packages/contracts/haryx/agent-share-plan.json`

```
haryx ai profile agents share --to AGENT [--from AGENT] [--kind skill|mcp] [--name NAME]...
                              [--replace] [--dry-run] [--yes] [--json]
```

```
{ schemaVersion: 1, to: "antigravity", dryRun: true, backupId: null | "20261209-…",
  actions: [{ kind: "skill" | "mcp", name, from: "claude-code",
              action: "link" | "copy" | "add" | "replace" | "skip",
              target: "~/.gemini/config/skills/archify",
              secret: false,                       // writes a secret value into target
              notes: ["copied: symlinks need Developer Mode"],
              skipReason: null | "from-plugin" | "builtin" | "unsupported-transport"
                          | "file-has-comments" | "exists" | "source-broken",
              snippet: null | "…block to paste…" }],
  failed: null | { name, message } }
```

- Without `--name`, the actions are everything `--to` lacks (and, with `--replace`, every different
  copy). `--from` defaults to the copy the row's reference hash comes from.
- `snippet` never carries a secret value: placeholders `${NAME}` stand in for them.
- The apps call it twice: `--dry-run --json` for the preview, then the ticked names with `--yes`.

### `agent-inventory.json` (part 1), additive

`against.items[]` gains `agent`, so a comparison has one line per (kind, name, agent), and
`against.covers` lists every agent the profile holds. Older apps that ignore `agent` still read it.

### Profile manifest, additive (schema stays 1)

- New category `other-agents` (the name `agents` is already Claude Code's subagents). Its files: `files/agents/shared/skills/<name>/…` (skills read from
  `~/.agents/skills`, stored once), `files/agents/<agent>/skills/<name>/…` (an agent's own skills),
  `files/agents/<agent>/mcp.json` (that agent's servers in one HaryX form: `transport`, `command`,
  `args`, `env`, `url`, `headers`, `enabled`), with home paths and secrets tokenized as today.
- Manifest fields `agent_skills: [{agent, name, origin, path}]` and `agent_mcps: [{agent, path}]`,
  left out when empty. Skills are applied as included folders (`Target::Extra`, whose stored path may
  now also be `files/agents/<agent>/skills/<name>`); servers through `Target::AgentMcp` and the share
  writers. A folder an apply creates is recorded whole in the backup, so rollback removes it.
- An older haryx ignores the category: `Manifest::category_set` drops names it cannot parse, so it
  applies the Claude Code part only. A test pins that.

## Where it writes, per agent

| Agent | Skills go to | MCP file and how it is written |
|---|---|---|
| Claude Code | `~/.claude/skills` | `~/.claude.json` `mcpServers`, under `claude_config_lock` as `ai profile apply` does |
| Codex | `~/.codex/skills` | `config.toml` `[mcp_servers.<name>]` with **`toml_edit`** (keeps comments and caveman's managed blocks; the `toml` crate would drop them) |
| Gemini CLI | `~/.gemini/skills` | `settings.json` `mcpServers` (`httpUrl` for HTTP, `url` for SSE) |
| Antigravity | `~/.gemini/config/skills` | `~/.gemini/config/mcp_config.json` (`serverUrl`) |
| OpenCode | `~/.config/opencode/skills` | `opencode.json` `mcp` (`type: local` with a command array, `environment`) |
| GitHub Copilot | `~/.copilot/skills` | `~/.copilot/mcp-config.json`; VS Code's `mcp.json` only when it has no comments |
| Cursor | `~/.cursor/skills` | `~/.cursor/mcp.json` |
| Windsurf | `~/.config/devin/skills` (`%AppData%\devin`) | `mcp_config.json` there |

Every JSON write keeps key order (`serde_json` `preserve_order`) and is atomic (temp file + rename).
What a target cannot express is listed in `notes` ("not carried: bearer_token_env_var"), and a
transport it does not support is a skip.

## Work, in order

| # | Task | Depends | Model | Proof |
|---|---|---|---|---|
| 1 | Contracts: `agent-share-plan.json`, `against.agent`, manifest `agents`; README rows | — | sonnet | fixtures parse in the CLI test |
| 2 | Core writers in `agents/share/`: skill link with copy fallback, one MCP writer per dialect (`toml_edit` added for Codex), JSONC refusal with snippet, one backup per run through `profile::apply`'s backup store | 1 | opus | unit tests per dialect on fixture homes: add, replace, comments kept in TOML, JSONC refused, Windows copy fallback (simulated), rollback restores bytes exactly |
| 3 | `haryx ai profile agents share`: plan, `--dry-run`, `--yes`, `--json`, partial failure | 2 | opus | integration test: dry run writes nothing; apply then rollback leaves every file byte-identical |
| 4 | Profile format: collect, show, diff, apply, export/import and `sync profile push/pull` carry `agents`; old-reader compatibility test | 2 | opus | profile round trip on fixtures; a manifest with `agents` loads in the current reader with the category ignored |
| 5 | `--against` covers every agent the profile holds | 4 | sonnet | contract test; real `work` profile |
| 6 | macOS: side panel actions, column menu, preview sheet, Undo banner, compare across agents | 3, 5 | opus | `swift test`; on screen: add, replace, undo, compare |
| 7 | Windows: the same | 3, 5 | opus | `npm run check`, `npm test`, `cargo test` |
| 8 | Docs: DESIGN.md, user guide, CHANGELOG, roadmap, this plan | 6, 7 | haiku | — |
| 9 | Checks on all three surfaces, macOS on screen, independent review of the whole diff | 8 | fable (review) | all green; review findings fixed |

Tasks 6 and 7 run in parallel. Each task is one commit.

## Risks

- **Writing other vendors' files.** A format we misread could break an agent's config. Every
  write is backed up first, previewed, atomic, and undoable. Tests pin each dialect on today's
  layouts. Unknown keys are preserved, because entries are merged into the document, not rebuilt.
- **`~/.claude.json` is rewritten by Claude Code all the time.** The write goes through the same
  lock and merge `ai profile apply` uses.
- **Secrets copied into more files.** This is the owner's choice. The preview flags every one, and
  the JSON output never contains a value.
- **Sync size.** A synced profile is capped at 10 MB (`sync/profiles.rs` `MAX_BYTES`). Skill folders
  on the owner's machine total about 200 MB (`~/.claude/skills` alone is 77 MB), so a push with
  skills can already exceed the cap. Exported files have no cap. The plan does not change the cap.
  A push that would exceed it fails with the size and says to save the profile again with
  `--exclude history,other-agents` (the largest skills are not listed). *Decision for later if this bites: store skills by
  reference (repo + commit) instead of by content.*
- **Windows links.** A directory junction needs no privilege (HaryX already makes them for session
  profiles); only a volume without reparse points refuses, and then the skill is copied and can
  drift; the preview says so. Not yet seen on a real Windows machine.
- **Replacing a skill folder** moves the old one into the backup first, never deletes it.

## Lessons

- The first build trusted a profile's `origin` for other agents' skills, so an imported profile
  could restore a "skill" anywhere in the home folder that the include-dir denylist does not name
  (e.g. `~/.codex`, with a `config.toml` inside). The independent review caught it before merge.
  A stored skill must now restore exactly at its agent's own skill folder plus its name, and an
  agent's name must be one HaryX knows. The rule to keep: anything a profile names is untrusted
  input, checked against where HaryX itself would put it, not against a denylist.
- The same review found that the apply confirmation listed Claude Code's MCP commands but not the
  other agents', that applying over a skill link wrote through to the linked folder, that a replace
  dropped keys only the target had, and that the apps counted shared items differently. All fixed,
  each with a test; the share JSON now lists `done`.

## Out of scope

- Plugins, hooks, instruction files (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`), subagents, commands.
- Project-level setup in repositories.
- Running an agent's CLI to install anything (`agy plugin import`, `codex mcp add`): HaryX writes
  the files those commands would write, and nothing else.
- Keeping linked copies in step automatically: a link needs nothing; a copy is refreshed only by
  sharing again with Replace.
- Raising the sync size cap.
