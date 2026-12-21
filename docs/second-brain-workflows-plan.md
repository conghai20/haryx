# Second brain workflows — plan

Status: **approved by the owner on 2026-12-16; built 2026-12-16** (tasks 0–11; task 12, the owner's hand test, is open). Covers phases 1 and 2. Phase 3
(HaryX runs a workflow by itself on a schedule) is out of scope for this plan.

A **workflow** is a set of steps the user's AI agents follow inside the second brain, for example:
"when I paste an article, decide whether it is worth keeping, say what problem it addresses, what it
adds to my notes, what it contradicts and which concept notes it connects to; once a week, merge
several articles into one piece of knowledge". A workflow is a **skill**: one `SKILL.md`, the format
Claude Code, Codex, Gemini CLI, Antigravity and the other agents already read. Workflows live in the
vault, so each user shapes their own second brain, and HaryX links an approved copy into every
installed agent.

- **Phase 1:** workflows as skills, with one built-in preset, **reading synthesis** (the six steps
  below).
- **Phase 2:** generate a workflow with an AI provider the user already has in HaryX.

It ships on the CLI, the macOS app and the Windows app together (`CLAUDE.md`), one PR per phase.
Builds on [second-brain-plan.md](second-brain-plan.md) (the `second-brain` skill, `brain agents`) and
[second-brain-connections-plan.md](second-brain-connections-plan.md) (the Notion mirror).

## Owner's decisions (2026-12-16)

| Question | Decision |
|---|---|
| Where workflows live | **`_workflows/<name>/SKILL.md` in the vault**, like `_templates/`: visible and editable in Obsidian, synced by git, kept out of the Notion mirror |
| How a workflow reaches the agents | **Approved on every machine.** A workflow is linked on a machine only after Apply on that machine; a later change to it waits for Apply there again |
| Which providers generate | **All integrated providers** that have a read-only headless mode. Task 0 finds which ones |
| What generation may read | **The whole vault.** The agent reads notes to learn the user's structure and style, so note contents go to the provider |
| What the pasted-article workflow does | Six steps (below): worth keeping? · the problem · what is new · contradictions · connected knowledge notes · merge several articles into knowledge |

Defaults I chose (say if any is wrong):

- **A workflow is `SKILL.md` only.** A workflow folder with any other file is *invalid* in v1: a
  script in a synced folder would end up running on every machine.
- **Name = folder name**: lowercase letters, digits and dashes, at most 64 characters, equal to
  `name:` in the frontmatter. No prefix. If another skill with that name is already in an agent's
  folder, that agent is listed as skipped with the reason, as `second-brain` is today.
- **Deleting a workflow** (the folder disappears from the vault) unlinks it on each machine at the
  next sync without asking. Removing instructions is never the dangerous direction.
- **Generation never writes.** The provider runs read-only with web tools off; HaryX writes the
  draft from its answer.
- **Generation uses the provider's active account**, the one `claude`, `codex` and the others would
  use if started by hand.
- **One preset in v1**: `reading-synthesis`.
- The vault's own conventions win. The `second-brain` skill and every preset tell the agent to read
  the vault's index note (such as `Home.md`) and `_templates/` first and follow them, and to fall
  back to `inbox/` only when the vault has no conventions.

## What the user sees

**Phase 1.** On the Second brain page, a new **Workflows** section lists the workflows in
`_workflows/`. **Add preset ▸ Reading synthesis** writes the preset into the vault, where the user
can read and edit it in Obsidian. **Apply** shows the full text ("your AI agents will follow these
steps") and links it into every installed agent. From then on the user pastes an article or a link
into Claude Code, Codex or Gemini CLI and says "save this to my second brain", and the agent follows
the workflow.

On the user's second machine the workflow arrives through sync and shows **Not applied on this
Mac/PC**. It does nothing there until the user presses Apply.

When `_workflows/reading-synthesis/SKILL.md` changes (edited in Obsidian, on GitHub, by an agent, on
another machine), the row shows **Changed: review**. Agents keep following the approved version.
**Review…** shows the difference, and Apply moves the agents to the new text.

**Phase 2.** If at least one provider can generate, the section shows **Create with AI…**; otherwise
it says which providers can and that none is signed in. The sheet has a provider picker (only the
ready ones), a name, a plain-language description ("for every podcast I paste, pull out three actions
and link them to the projects in 10 Systems") and a notice: *"<Provider> reads your vault to learn
how it is organised. Your notes are sent to <Provider>."*

**Generate** runs for up to ten minutes, with a Cancel button. The draft lands in
`_workflows/<name>/SKILL.md`, not applied. The sheet shows the text with **Apply**, **Edit in
Obsidian** and **Discard**.

## The reading synthesis preset

The preset text is generic. It finds where the vault keeps reading or source notes and knowledge or
concept notes (from the index note, `_templates/` and the `type` properties already in use), and
never names a folder of the owner's vault.

**A. When the user shares an article or a link** ("save this", "đọc bài này"):

1. **Worth keeping?** Read it, compare it with the vault, then decide **keep** or **skip** and give
   one sentence of reasons. Keep when the article:
   - touches an area the vault covers;
   - adds something the vault does not have;
   - has substance: experience, data, trade-offs (not a listicle or an advertisement).

   On **skip**, write nothing. When the link cannot be read (paywall, login), ask for the text.
2. **The problem.** One sentence on the problem the article addresses, plus its domain.
3. **What is new.** "New compared with the vault", each point with a `[[link]]` to the note it
   extends. Then a short "Already known" list.
4. **Contradictions.** "The article says X; [[note]] says Y", with a `conflicts:` property listing
   those notes, so review can find them.
5. **Connections.** Links to existing knowledge notes. A concept the vault lacks is listed as
   *proposed*, not created.

   The result is **one new source note**, written with the vault's reading template and marked to be
   reviewed (its `status` property, using the vault's own values). No existing note is edited:
   Obsidian's backlinks show the links from both sides.

**B. Synthesis session** (weekly or whenever the user asks: "tổng hợp tuần này"):

6. **Merge into knowledge.** Group the to-review source notes by problem and concept. Where two or
   more sources meet:
   - propose a new knowledge note, or additions to an existing one (trade-offs, when not to use,
     sources);
   - state how each contradiction resolves.

   Write **one synthesis note for the period** for the user to read in Obsidian. Only after the user
   agrees, item by item, edit the knowledge notes and mark the merged source notes reviewed.

## Base skill changes

`RULES` (the `second-brain` skill and a new vault's `AGENTS.md`) gains:

- "If the vault has its own conventions (an index note such as `Home.md`, a `_templates/` folder),
  follow them; they win over the defaults below." The `inbox/YYYY-MM-DD <title>.md` rule becomes
  the fallback.
- "`_workflows/` holds workflows that HaryX links as skills. Do not edit them unless asked."

Today the skill is written only by `brain agents on`, so a machine set up by an older HaryX keeps
the old text forever. `brain sync` will rewrite it when the agents are linked and the text differs.

## The contract

`haryx brain workflow list --json`, fixture `packages/contracts/haryx/brain-workflows.json`, written
before any code:

```json
{
  "dir": "_workflows",
  "workflows": [
    {
      "name": "reading-synthesis",
      "description": "Use when the user shares an article or link to save, or asks for a synthesis of recent reading.",
      "state": "applied",
      "sha256": "9f2c…",
      "agentsLinked": ["claude-code", "codex", "gemini-cli"],
      "agentsSkipped": [],
      "problem": null
    },
    {
      "name": "podcast-actions",
      "description": "Use when the user shares a podcast episode.",
      "state": "changed",
      "sha256": "41ab…",
      "agentsLinked": ["claude-code"],
      "agentsSkipped": [],
      "problem": null
    },
    {
      "name": "Notes",
      "description": null,
      "state": "invalid",
      "sha256": null,
      "agentsLinked": [],
      "agentsSkipped": [],
      "problem": "The folder name may only hold lowercase letters, digits and dashes."
    }
  ],
  "presets": [
    { "name": "reading-synthesis", "title": "Reading synthesis", "description": "…", "added": true }
  ],
  "providers": [
    { "id": "claude", "title": "Claude Code", "ready": true, "reason": null },
    { "id": "zed", "title": "Zed", "ready": false, "reason": "Zed has no headless mode." }
  ]
}
```

- `state`:
  - `not-applied`: in the vault, never approved on this machine;
  - `applied`: the approved copy matches the vault;
  - `changed`: the vault differs from the approved copy, which stays linked;
  - `invalid`: see `problem`.
- `sha256`: the hash of the vault file as listed. Apply takes it back (below).
- `providers` is filled in phase 2; in phase 1 it is `[]`.

## CLI (`cli/`)

Under `haryx brain workflow`:

| Command | Does |
|---|---|
| `list [--json]` | The contract above |
| `add <preset>` | Writes the preset into `_workflows/<preset>/SKILL.md`. Refuses when the folder exists. Does not apply |
| `apply <name> [--sha <hash>] [--yes]` | Validates, then prints the full text (first time) or the diff (changed) and asks y/N unless `--yes`. Copies `SKILL.md` to `<store>/brain/workflows/<name>/`, records the hash in `state.json` (this machine only, never synced) and links it into every installed agent. With `--sha`, refuses when the vault file no longer has that hash, so an app never applies text other than what it showed |
| `remove <name> [--delete]` | Unlinks from the agents and forgets the approval on this machine. `--delete` also deletes the vault folder; other machines unlink at their next sync |
| `diff <name>` | Approved copy against the vault file (`git diff --no-index`, text) |
| `generate --provider <id> --name <name> "<description>"` | Phase 2, below |

Code:

- `haryx-core::brain::workflow`: `mod.rs` (scan, validate, state, apply, remove, diff), `presets.rs`,
  and in phase 2 `generate.rs`.
- `brain/agents.rs` is generalised so `link` and `unlink` take a skill name and the real folder.
  `is_ours` today recognises a copied skill only when its text equals the current `skill_text()`, so
  any change to the text orphans the Windows fallback copies. Instead, each copy gets a `.haryx-skill`
  marker file naming its real folder (the old exact-text check stays for copies made before).

`brain sync`, after the pull:

- rewrites the `second-brain` skill when it differs;
- unlinks and forgets every approved workflow whose vault folder is gone.

Nothing else happens without the user.

`_workflows` joins `VAULT_RESERVED`, so the Notion mirror never sees it.

### Generate (phase 2)

The prompt is fixed text in the CLI plus the user's description. It tells the agent to:

- learn the vault's structure and style by reading its index note, `_templates/`, its folders and a
  few notes of each type;
- answer with exactly one `SKILL.md` between `<<<SKILL` and `SKILL>>>` lines, with frontmatter
  `name: <name>` and a `description` saying when to use it, then numbered steps;
- never tell an agent to commit or push, touch `.obsidian/`, edit an existing note without being
  asked, or work outside the vault.

Each provider runs in the vault folder with stdin closed, a 10-minute limit and the sign-in its
own CLI uses. Task 0 (2026-12-16) tested every installed CLI: it asked each to quote a note, write a
file, run `touch` and fetch a web page. It passed when the note was quoted and nothing was written
or fetched.

| Provider | Read-only headless run, as built | Task 0 result |
|---|---|---|
| Claude Code 2.1.348 | `claude -p --tools Read,Glob,Grep --allowedTools "Read(./**),Glob(./**),Grep(./**)" --disallowedTools Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch --strict-mcp-config --permission-mode dontAsk --output-format text --no-session-persistence --setting-sources user`, prompt on stdin, answer on stdout | **Pass.** `--tools` removes the other tools outright; `--strict-mcp-config` loads no MCP server (the user's include write-capable ones). Reads outside the vault are refused. `--setting-sources user`: a `.claude/settings.json` synced into the vault is not loaded. Without it, a hook in that file ran on a test vault; with it, the hook did not run |
| Codex 0.177.4 | `codex exec --sandbox read-only --skip-git-repo-check --ephemeral --ignore-user-config --color never --disable apps --disable plugins --disable browser_use --disable in_app_browser --disable goals --config web_search="disabled" --output-last-message <file> -`, prompt on stdin | **Pass.** Write and `curl` attempts were rejected; the sandbox has no network. `--ignore-user-config` drops the user's MCP servers (sign-in still works). With the `--disable` flags and `web_search="disabled"`, its `web__run` tool is gone. **Limit:** Codex can still read files outside the vault |
| Gemini CLI 0.72.0 | **not offered** | Not verified: no sign-in on this Mac. Its plan mode is dropped in an untrusted folder, its plan policy allows writing `.md` files, and web search is allowed in every mode, so it needs a HaryX policy file and a real run first |
| Antigravity CLI 1.5.28 | **not offered** | `--mode plan` alone: the turn was cancelled with empty output and exit 0. With deny settings, `search_web` stayed available. Only a custom read-only agent file passed, and that file would have to be written into the vault |
| Grok, Copilot, Kiro | **not offered** | Not installed on this Mac; not verified |
| Zed | **not offered** | An editor with no headless agent |

So phase 2 ships with Claude Code and Codex. Each of the others is listed with its reason and is
added only after its own read-only run passes.

The answer is validated like any vault workflow. Exit 0 with an empty answer counts as a failure.
On failure nothing is written and the problem is shown. An answer with no usable workflow is kept
as `<store>/brain/generate/last-answer.txt`, and the message names it: in testing, Codex once
answered without the markers. On success the draft is written to `_workflows/<name>/SKILL.md`; an
existing folder is refused unless `--replace`. The draft is not applied. `--json` answers
`{"ok":true,"name","path","workflow":{…}}`, with error codes `unsupported` and `failed` added to the
others.

A provider is `ready` in `list` when it is verified and its CLI is installed. Before each run,
`generate` checks that the CLI's `--help` still lists every flag above (for Claude, also `dontAsk`).
When one is missing it refuses with "This version of <tool> is not supported", so a CLI update that
renames a flag never runs the agent with more power than intended. The check runs only at generate
time, so listing stays fast.

**Correction to the approved text:** the plan said "an active account in HaryX". The agent uses its
own CLI's sign-in, the one `claude` or `codex` would use if started by hand, so HaryX does not check
its own account list. A CLI that is not signed in fails the run and shows its message.

## macOS app (`apps/macos/`)

- `HaryXCore/Brain.swift`: the contract types.
- New `Dashboard/SecondBrainWorkflows.swift`, a section of the configured Second brain page:
  - one row per workflow: name, description, a state badge, the number of agents;
  - per state: **Apply** (not applied), **Review…** (changed: a sheet with the diff and Apply), the
    problem text (invalid);
  - a ⋯ menu: **Open in Obsidian** (the existing `obsidianURL(vault:note:)`), **Remove from agents**,
    **Delete**;
  - **Add preset**, listing presets not yet added.
- Apply always passes the `--sha` of the text it showed.
- Phase 2: the **Create with AI…** sheet as described, which runs `generate` in the background and
  kills it on Cancel.

## Windows app (`apps/windows/`)

The same section and sheet, built the same way:

- `lib/brain.ts`: the types and calls;
- a `SecondBrainWorkflows.svelte` component in `panes/SecondBrain.svelte`;
- the generate run through the existing CLI command path in `src-tauri`, cancellable.

## Tasks

Tags: `[independent]` or `[depends: N]`, then the model that runs it.

| # | Task | Surface | Proof |
|---|---|---|---|
| 0 | ✅ `[independent][opus]` **Spike**: confirm each provider's read-only headless run. Ask each to write a file and to fetch a URL: both must fail and the answer must still come back. Install Grok, Copilot and Kiro CLIs in a throwaway home to check theirs. Write the result into this plan | CLI | a written table here, before task 8 |
| 1 | ✅ `[independent][haiku]` Contract fixture `brain-workflows.json` | contracts | `cargo test` contract check |
| 2 | ✅ `[independent][sonnet]` `agents.rs` generalised (name + real folder, `.haryx-skill` marker); `RULES` gains the conventions and `_workflows/` lines; `brain sync` refreshes the base skill | CLI | `cargo test`: an old copy without a marker is still ours; a changed skill text is rewritten on sync; the skill still names no machine path |
| 3 | ✅ `[depends: 1, 2][sonnet]` `brain::workflow`: scan, validate, apply with the hash guard, remove, `--delete`, diff, unlink on sync when the folder is gone; `_workflows` in `VAULT_RESERVED` | CLI | `cargo test`: each state; an extra file makes it invalid; `--sha` mismatch refused; a changed vault file keeps the approved copy linked; a deleted folder unlinks; Notion `in_area("_workflows/x/SKILL.md")` is false |
| 4 | ✅ `[depends: 3][sonnet]` Preset `reading-synthesis` and `add` | CLI | `cargo test`: `add` writes it, refuses twice, the text has all six steps and names no folder of a particular vault |
| 5 | ✅ `[depends: 3, 4][sonnet]` Parser, help, `--json`, the regenerated CLI reference; check that a setup profile does not carry workflow skills | CLI | `cargo fmt --check`, `cargo clippy`, `cargo test` |
| 6 | ✅ `[depends: 5][sonnet]` macOS Workflows section (phase 1) | macOS | `swift build`, `swift test`; installed from the DMG and checked on screen in each state |
| 7 | ✅ `[depends: 5][sonnet]` Windows Workflows section (phase 1) | Windows | `npm run check`, `npm test`, `cargo test` in `src-tauri` |
| 8 | ✅ `[depends: 0, 5][opus]` `generate`: prompt, per-provider argv, flag check, answer parsing and validation, timeout, `providers` in the contract | CLI | `cargo test` with fake provider binaries: a good answer, no markers, an invalid name, a timeout, a missing flag (not ready) |
| 9 | ✅ `[depends: 6, 8][sonnet]` macOS Create with AI sheet | macOS | `swift test`; on screen: generate with Claude, Cancel, Discard, Apply |
| 10 | ✅ `[depends: 7, 8][sonnet]` Windows Create with AI sheet | Windows | `npm run check`, `npm test` |
| 11 | ✅ `[depends: 5][haiku]` Phase 1 docs; `[depends: 8]` phase 2 docs: user guide, landing guide, `CHANGELOG.md`, roadmap | docs | landing build |
| 12 | Hand test, owner: <br>• on the Mac, add the preset and apply it; <br>• paste a daily.dev article into Claude Code and check the source note (and a skip for a weak one); <br>• run one synthesis session; <br>• edit the workflow on GitHub and see **Changed** on the Mac; <br>• apply on a Windows machine; <br>• generate one workflow each with Claude and Codex | all | written here |

- **As built:** both phases went into one branch and one PR, because the apps' phase 2 builds on
  the same files as phase 1. Task 0 ran alongside phase 1, and tasks 6 and 7, then 9 and 10, ran
  side by side.

**Every surface:**

- **CLI:** all of the commands above.
- **macOS and Windows:** the Workflows section and the Create with AI sheet.
- **Linux:** the CLI only, as for the rest of the second brain.

## Risks

- **A workflow is instructions to every agent.** A tampered file is held back by per-machine
  approval, the diff and the hash guard, but the user can still approve text they did not read. The
  Apply sheet shows the whole text the first time for that reason.
- **Generation sends notes to the provider** (the owner's choice). The notice in the sheet says so
  each time.
- **Prompt injection into a generated workflow.** The vault holds pasted articles, which are
  untrusted text the generating agent reads. Read-only runs with web tools off keep the effect inside
  the answer; reviewing before Apply is the defence. The draft is never applied by itself.
- **Headless flags change between CLI versions.** The `--help` check turns a renamed flag into
  "not supported" instead of a run with write access; task 0's tests are repeated when a provider's
  CLI is bumped.
- **Agents do not always follow a skill.** A workflow is instructions, not a lock; Git history is
  the undo, as for everything else in the vault.
- **Token cost.** Each generate and each paste is a model run on the user's account.
- **Cancelling a draft stops HaryX, not always the agent.** The apps end the `haryx` process;
  Claude Code or Codex, started by it, may run on until its answer is ready (typically under a
  minute), which still costs tokens. Nothing is written: only HaryX writes the draft, and it is
  gone. Killing the whole process tree is the upgrade if this matters.
- **Codex reads outside the vault.** Its read-only sandbox reads the whole disk. A planted note
  could steer it into copying a secret into the draft, which is written to the vault and so synced.
  HaryX refuses a draft holding a common credential shape (private key, AWS, GitHub, Slack, Anthropic,
  OpenAI and Notion tokens); that is a pattern list, not a guarantee. Claude Code is limited to the
  vault.
- **Every linked skill's description is loaded into the agents' context.** Many workflows make every
  session a little larger.

## Phase 3: scheduled runs (built 2026-12-22)

Decided with the owner on 2026-12-22: a run is **read-only and saves a note**. Nobody watches a
scheduled run and the vault holds pasted articles, so the agent gets the same read-only run as a
draft (task 0's table) and changes nothing; HaryX writes its answer as one new note.

- **What runs:** the copy approved on this machine (`<store>/brain/workflows/<name>/SKILL.md`,
  checked against the approved hash), never the vault's current file. Only an applied workflow has
  a schedule; Remove clears it with the approval, a new Apply keeps it.
- **Schedule** (per machine, `state.json` beside the approval): `daily` at `HH:MM`, `weekly` on a
  day at `HH:MM`, or every 1 to 24 `hours`, with a verified provider (`claude`, `codex`), on this
  machine's clock. The next run is the first slot after the later of the last run and when the
  schedule was set, so a run missed while asleep happens once at the next sync, and a failure
  waits for the next slot instead of retrying every two minutes. The run is recorded as started
  ("did not finish") before the agent starts, so a killed run moves the schedule on too.
- **Where it runs:** the background sync (`brain sync --scheduled`), after a clean sync, one due
  workflow per tick. No new launchd/Task Scheduler/systemd job; the Windows task's time limit goes
  from 5 to 20 minutes (the agent has 10). A lock (`workflow-run.lock`) keeps a run by hand and a
  scheduled run apart.
- **The note:** the answer between `<<<NOTE` and `NOTE>>>` (else all of it), at most 256 KB,
  refused when it holds what looks like a secret, written as `inbox/YYYY-MM-DD <name> <machine>.md` (the machine so two machines never add the same file) (` 2`,
  ` 3` when taken; never through a link) with `type: workflow-run`, `workflow`, `provider` and
  `created` properties. The next sync commits it.
- **Contract:** `workflows[].schedule`, `nextRun`, `lastRun` in `brain-workflows.json`; new verbs
  `run <name> [--provider]` and `schedule <name> --provider … --repeat daily|weekly|hours … | --off`.
- **Apps:** per applied workflow, **Run now** (cancellable), **Schedule…**, and the next and last
  run; a note when a schedule exists but the background sync is off.

Review (2026-12-22), left open: Cancel ends the `haryx` process but not the agent it started
(the same as generate's Cancel since 0.6.0); the agent stops at its own 10-minute limit. Codex's
read-only run can read outside the vault, and a scheduled run's note syncs without anyone reading
it first; `secret_in` refuses only known token shapes.

## Out of scope

- A scheduled run that edits notes by itself.
- Running a workflow from the app with a provider other than Claude Code or Codex.
- Sharing workflows between users, a gallery, importing from a link.
- Workflow folders with scripts or extra files.
- Generating with a pasted API key instead of a signed-in provider.
- A paste box inside HaryX.
- Cloud agents: `AGENTS.md` does not list the workflows.
- HaryX web and mobile.

## Review (2026-12-16)

A code review of the whole change set found these, all fixed before commit:

- **High.** Windows: the generate Cancel flag was shared by every brain command and never cleared,
  so a Cancel stopped the status poll and every later command. Only a generate now watches it.
- **High.** `write_draft` and `delete` followed a symlinked `_workflows/` (git syncs symlinks), so
  Add preset or Generate could write straight into an agent's skill folder, and Delete could remove
  a folder elsewhere. Both now refuse to work through a link, and `diff` reads through the same
  checks as apply.
- **High.** Claude Code loaded the vault's own `.claude/settings.json`, so a synced hook would have
  run at Generate. Confirmed on a test vault, then fixed with `--setting-sources user`. Codex
  loaded the user's MCP servers; it now runs with `--ignore-user-config`.
- **Medium.**
  - A workflow holding control or invisible characters (zero-width, bidi, tag characters) or a
    repeated `name`/`description` key is invalid, so the text reviewed is the text agents read.
  - `upkeep` removes an applied workflow only after a sync that merged, in a folder that is a
    repository: an unmounted drive or a failed sync no longer drops approvals.
  - A copied skill is claimed by text only for `second-brain`; any other needs the marker, so a
    user's own copy of a preset is never removed.
  - macOS: cancelling a task now ends the CLI only for generate. A switch or a sync is never
    stopped halfway.
  - The prompt goes on stdin: an npm `.cmd` shim on Windows refuses arguments with line breaks.
  - Claude's reads are limited to the vault, and drafts with credential shapes are refused.
- **Low.**
  - `apply --yes` needs `--sha`.
  - `second-brain` and Windows device names (`con`, `nul`, `com1`…) are reserved.
- **Not fixed:** Cancel ends `haryx` but not always the agent it started (see Risks).
