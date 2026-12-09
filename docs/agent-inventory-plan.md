# Plan: what every coding agent on this machine can use — skills, MCP servers, plugins

Status: **built 2026-12-09, not committed**, on branch `feat/agent-inventory` (worktree
`../haryx-agent-inventory`). Tasks 1–6 done; task 7: checks green on all three surfaces, macOS seen
on screen (Skills, MCP servers, Only gaps, the side panel, Compare with `work`). Not yet seen: the
Windows app on a Windows machine, dark appearance on macOS, Windsurf on a real install.

This is part 1 of sharing a setup between coding agents. It only reads. Part 2 (copying skills and
MCP servers from one agent to another, through `ai profile plan/apply`) gets its own plan once this
one has shipped.

## Problem

Several coding agents run on one machine. Each keeps its skills, MCP servers and plugins in its own
place and its own format, and some read each other's folders. Nobody can say what a given agent can
actually use. On the owner's machine, 2026-12-09:

- Claude Code has 106 skills and 8 MCP servers. Antigravity has no user skills and an empty
  `mcp_config.json`.
- Codex looked short of about 100 skills. It is short of about 60: it also reads `~/.agents/skills`.
  You only see that when you count what each agent reads, not what each folder holds.
- 46 skills sit in `~/.agents/skills`. 23 of them reach `~/.claude/skills` as symlinks; the rest are
  separate copies that can drift apart.

`haryx ai profile show` already lists the Claude Code part (`ai-profile-plan.md`). This plan widens it to
every agent.

## Owner's decisions (2026-12-09)

| Question | Decision |
|---|---|
| Agents | Claude Code, Codex, Gemini CLI, Antigravity CLI, OpenCode, GitHub Copilot (CLI and VS Code), Cursor and Windsurf when installed, plus the shared `~/.agents/skills` folder |
| What is listed | Skills, MCP servers, plugins/extensions. Hooks, instruction files, subagents and commands are left out |
| Where | The Setup profiles page, on both apps. No new page; the page stops saying "For Claude" |
| Scope | User level only (each agent's home). Project folders are out of scope |
| Compare across machines | Yes: compare this machine with a saved or synced profile. Until part 2 widens the profile format, that comparison covers Claude Code only |
| View | **What each agent can use**: every place the agent reads, in its own order of precedence, with the place each item comes from |
| How it is read | **Files only.** HaryX never runs an agent's CLI to read its state. Where enabled/disabled is not in a file, it shows as "unknown" |
| Agents not installed | Left out of the table. One line under it says which known agents are not on this machine |

## Where each agent keeps them (scan + vendor docs, 2026-12-09)

Paths are macOS/Linux; `~` is `%USERPROFILE%` on Windows unless noted. "Verify" means the vendor
docs do not say, and task 1 must check it.

| Agent | Detected by | Skill folders, in precedence order | MCP servers | Plugins / extensions |
|---|---|---|---|---|
| Claude Code | `claude` on PATH | `~/.claude/skills`; plugin skills | `~/.claude.json` `mcpServers`; plugin MCPs | `plugins/installed_plugins.json` + `settings.json` `enabledPlugins` |
| Codex | `codex` | `$CODEX_HOME/skills` (default `~/.codex/skills`, including `.system`), `~/.agents/skills` | `config.toml` `[mcp_servers.<name>]` | `config.toml` `[plugins."<id>"] enabled`; `plugins/cache/<marketplace>/` |
| Gemini CLI | `gemini` | `~/.agents/skills` (wins on a name clash), `~/.gemini/skills`; extension skills | `~/.gemini/settings.json` `mcpServers` (`url` = SSE, `httpUrl` = HTTP) | `~/.gemini/extensions/<name>/`; enabled state: verify |
| Antigravity CLI | `agy` | `~/.gemini/config/skills`, `~/.gemini/antigravity-cli/skills`, `~/.gemini/skills`, plugin skills. **Does not read `~/.agents/skills`.** `haryx-agy-N/builtin/` is Antigravity's own and is shown as built-in, never written | `~/.gemini/config/mcp_config.json` `mcpServers` (`serverUrl`); plugin `mcp_config.json` | `~/.gemini/config/plugins/<name>/plugin.json`; enabled in `~/.gemini/config/config.json` `plugins.<name>.enabled` (seen on disk) |
| OpenCode | `opencode` | `~/.config/opencode/skills`, `~/.claude/skills`, `~/.agents/skills` | `opencode.json(c)` `mcp` (on disk) or `mcp.servers` (V2 docs): read both. Local servers use `type: local` and `command` as an array | `opencode.json` `plugin` list + `~/.config/opencode/plugins/` |
| GitHub Copilot | `copilot`, or VS Code with Copilot | `$COPILOT_HOME/skills` (default `~/.copilot/skills`), `~/.agents/skills` | `~/.copilot/mcp-config.json` `mcpServers`; VS Code `Code/User/mcp.json` `servers` | `~/.copilot/installed-plugins/<marketplace>/<plugin>/` |
| Cursor | `cursor` / `cursor-agent`, or the app | `~/.cursor/skills`, `~/.agents/skills` | `~/.cursor/mcp.json` `mcpServers` | not listed (no documented location) |
| Windsurf (Devin) | `windsurf` / `devin`, or the app | `~/.config/devin/skills` (`%AppData%\devin` on Windows), `~/.agents/skills`; legacy `~/.codeium/windsurf/skills` | `~/.config/devin/mcp_config.json`; legacy `~/.codeium/windsurf/mcp_config.json` | not listed |

Shared folder: `~/.agents/skills`, written by `npx skills`; its sources are recorded in
`~/.agents/.skill-lock.json`. Agents that read it directly get its skills without a symlink.

Home overrides honoured: `CODEX_HOME`, `GEMINI_CLI_HOME` (HaryX's own per-account Gemini homes link
the shared items, so the default home is the one read), `COPILOT_HOME`, `XDG_CONFIG_HOME`.

## The user-facing flow

The user opens Setup profiles. At the top, a new section, **This machine**, shows one table: a row per
skill, MCP server or plugin, and a column per installed agent. Each cell says whether that agent can
use the item, can't, or has a different copy of it (same name, different content). A filter switches
between Skills, MCP servers and Plugins, a second filter keeps only the rows with a gap, and a search
field appears once there are more than 7 rows. Clicking a row opens the side panel: for each agent,
the place the item comes from, its status (ok, broken, holds a secret, needs a secret), and for an MCP
server its transport and command or host, never a secret value.

A **Compare with** menu lists the saved profiles, including ones pulled with `haryx sync profile pull`.
Choosing one adds a column for that profile. For now it fills only the Claude Code part, and the column
says so.

When something fails: an agent whose files cannot be read keeps its column, with the error in its
header. A file that is malformed (including JSONC that will not parse) marks that agent's items from it
as unknown, never as missing. An empty file (0 bytes) counts as nothing configured.

The saved-profiles list below the table is unchanged.

## The contract, written once

`packages/contracts/haryx/agent-inventory.json` is the contract; its README row describes every
field. In short:

```
{ schemaVersion: 1,
  agents: [{ id, name, home: "~/.codex", error: null | "message" }],      // installed agents only
  notInstalled: ["windsurf", …],
  items:  [{ kind: "skill" | "mcp" | "plugin", name, origin: null | "owner/repo",
             agents: [{ agent, source: "~/.agents/skills/archify", via: "own" | "shared" | "builtin" | "plugin:<name>",
                        hash: "sha256:…" | null, status: "ok" | "broken" | "secret" | "needs-secret",
                        enabled: true | false | null,
                        mcp: null | { transport: "stdio" | "http" | "sse", command, host, envKeys } }],
             shadowed: [{ agent, source }] }],
  against: null | { profile, covers: ["claude-code"],
                    items: [{ kind, name, state: "same" | "differs" | "only-here" | "only-there" }] } }
```

- Paths under the home folder are written with `~`, MCP commands included. Values of env vars,
  headers and tokens are never written; `envKeys` holds names only.
- A skill's `hash` is over its folder's files. An MCP server's hash is over what it runs, in a form
  that does not depend on the dialect (transport, program and arguments, URL, env names), so the
  same server in `~/.claude.json` and `config.toml` matches. Plugins have no hash.
- Plugins are matched by name across marketplaces (`claude-mem@thedotmack` in Claude Code and
  `claude-mem@claude-mem-local` in Codex are one row); `source` names the marketplace.
- An agent with a file that does not parse keeps its column, with `error` set. Its other files are
  still read. An empty file counts as nothing configured.
- Adding an agent is one entry in `cli/crates/haryx-core/src/agents/spec.rs`, with no app change.

Rules the CLI and both apps apply the same way (`Item::differs` / `has_gap`, `AgentInventory.differs`
/ `isGap`, `isDifferentCopy` / `hasGap`):

- **Different copy**: the entry's hash is known and is not the row's first known hash. An unknown
  hash (a folder that could not be read, shown as broken) is never "different".
- **Gap**: some installed agent has no entry, or holds a different copy. Plugins are never gaps,
  since they cannot move between agents.
- **Shadowed**: a later copy an agent does not use, listed only when its content is known to differ
  from the copy in use. An identical second copy is not news.
- A skill's hash leaves out `.git` and `node_modules`, follows each real folder once (a link back to
  a parent cannot loop), reads files in chunks and stops at 10,000 files.
- An MCP `command` shows its program only: `"npx srv --token=…"` shows `npx`.

## Work, in order

1. **Contract and fixtures.** `agent-inventory.json` and a README row. The fixture homes are built
   by the tests themselves (`agents/tests.rs`) from the real layouts above, secrets replaced.
   *Done.*
2. **CLI core** (`haryx-core/src/agents/`): one adapter per agent (detect, skill roots, MCP reader, plugin
   reader). Shared pieces: skill-folder hashing, symlink resolution (a skill reached through a symlink is
   one item with its real source), MCP normalisation, a JSONC reader (a small comment-stripper, no new
   crate), and the existing `Status` checks reused from `profile/inventory.rs` (`missing_paths`,
   secret detection). TOML through the `toml` crate already in `haryx-core`. Unit tests per adapter
   against the fixtures, including the empty, malformed and missing-file cases.
3. **CLI command** `haryx ai profile agents [--agent ID]... [--category …] [--gaps] [--against NAME] [--json]`,
   plain-text table without `--json`. `--against` reuses the live diff of `ai profile diff`, limited
   to skills, MCP servers and plugins (`diff::against_live_in`). A test checks the JSON keys against
   the contract fixture. *Done:* `commands/profile_agents.rs`; `--agent` is `--agent ID`,
   `--category` became `--kind`.
4. **macOS** (`ProfilesPane.swift`, `HaryXCore/Profiles.swift`): decode the contract, the This machine
   section, filters, search, the side panel, the Compare with menu; the page header drops "For Claude".
   `swift test` decode tests.
5. **Windows** (`Profiles.svelte`, the Tauri command that calls the CLI): the same section and states.
   `npm run check`, `npm test`, `cargo test`.
6. **Docs**: DESIGN.md (the table, its cells and the side panel on both apps), `user-guide.md`,
   CHANGELOG, roadmap (part 2 entry), this plan's status.
7. **Checks on all three surfaces**: `cargo fmt --check`, `cargo clippy`, `cargo test`; `swift build`,
   `swift test`; the Windows checks. macOS screenshots light and dark, with the owner's real setup and
   with a fixture home that has every agent. Windows: a hand test on a Windows machine, needed for the
   paths the docs do not give.

Tasks 4 and 5 both depend on 3 and can run in parallel. 6 and 7 run last.

## Risks

- **Other vendors' formats change without notice.** Each adapter fails alone (its agent's `error`);
  unknown keys are ignored; a version that moves a file shows as "nothing found", so the fixture tests
  pin today's layout and the CHANGELOG names the versions checked (Codex, Gemini CLI 0.72.0, agy 1.5.25,
  OpenCode 1.18.7).
- **Windows paths** are mostly undocumented. `%USERPROFILE%` equivalents are assumed and marked; the
  Windows hand test in task 7 confirms them, and any that differ are fixed before release.
- **Cursor and Windsurf** are not installed on any machine available here. They are tested on fixtures
  only, and that is said in the CHANGELOG.
- **Time.** On the owner's machine (183 skills, about 200 MB of skill folders) a read takes 0.9 s
  warm and 2 s cold (release build). Each real folder is hashed once per read, however many agents
  read it. No cache on disk: the apps read when the page opens and on Refresh, never on the poll.
- **Comparing is slow.** `--against work` takes about 10 s on the same machine, because the profile
  diff reads both copies of every skill and expands home-path tokens before hashing. The apps show it
  as a loading state of its own, and it runs only when the user picks a profile. Making the profile
  diff faster is its own change.
- **Privacy.** The output contains local paths (with `~`) and item names, nothing more. It is not
  synced. Comparing with a synced profile reads a profile already on this machine.

## Out of scope

- Writing anything: copying or linking skills, translating MCP entries between agents (part 2).
- Hooks, instruction files (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`), subagents, commands.
- Project-level setup (`.claude/`, `.agents/`, `.mcp.json`, `.cursor/` in repositories, and the
  per-project `projects.*.mcpServers` in `~/.claude.json`).
- Running agent CLIs (`agy plugin list`, `gemini extensions list`) to read state.
- Comparing the non-Claude agents across machines. That needs the profile format from part 2.
- VS Code profile-specific `mcp.json` files; only the default user profile is read.
- Antigravity's built-in skills and plugins (in each HaryX account folder
  `~/.gemini/haryx-agy-N/builtin/`): not listed. They are per account, cannot be shared, and a
  plain `agy` keeps them elsewhere. Codex's built-in skills (`~/.codex/skills/.system`) are listed.

## Checked on the owner's machine (2026-12-09)

- Codex reads `~/.codex/skills` (its `.system` built-ins live there) as well as `~/.agents/skills`.
- Antigravity keeps plugin on/off in `~/.gemini/config/config.json` `plugins.<name>.enabled`.
- OpenCode 1.18.7 writes `mcp` as a flat map; `mcp.servers` (V2 docs) is read too.
- `cursor-agent` in `~/.local/bin` is Cursor's CLI, so Cursor counts as installed with no app.
- VS Code's `code` counts for GitHub Copilot; the `copilot` CLI itself is not installed here.
- Gemini extension on/off: not read (no documented file); shown as unknown.

## Lessons

- The first build had the "different copy" and "gap" rules in three places that disagreed (the CLI
  and Windows treated an unknown hash as a difference, macOS did not), counted every plugin as a
  gap, and reported identical copies as shadowed. The review caught it before any screen showed it.
  The rules are now written once above and named in each surface's code comment; a change to one is
  a change to all three, per `CLAUDE.md`.

## Found on the way

- `provider::codex::limits::tests::active_account_reads_the_newest_log_and_inactive_ones_the_api`
  fails on `main` (5d5913c) before this work: its stub expects account `acct-b` to be read from the
  API. Not part of this plan.

- `~/.gemini` holds about 70 empty `projects.json.<uuid>.tmp` files (2026-12-04 to 12-07). They are
  probably left by an interrupted atomic write. HaryX only reads `projects.json`
  (`provider/gemini/usage.rs`), so they come from Gemini CLI or Antigravity CLI, not HaryX. Safe to delete
  by hand. Not part of this plan.
