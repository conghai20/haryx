# Plan: install, update, remove and adopt skills from HaryX

Status: **implemented** (2026-12-15) on the CLI, macOS and Windows. Manual Windows dialog testing remains open.

Install stages the requested skills in a temporary home before passing checked names to the
real install. Existing names direct the user to Update or Set source. The optional `sourceHint`
comes from a link and never establishes ownership. The live test uses a temporary home because
the upstream repository currently publishes only a skill already present on this Mac.

Part 3 of [agent-inventory-plan.md](agent-inventory-plan.md) and
[agent-share-plan.md](agent-share-plan.md). Part 1 shows what every agent can use, part 2 shares it
between agents. This part fetches skills from where they are published: it shows a skill's install
command, installs a repo's skills, updates and removes them, and gives a hand-installed skill a
source so the rest works for it too.

## Owner's decisions (2026-12-15)

| Question | Decision |
|---|---|
| What installs a skill | **`npx skills`** (Vercel's, which the owner already uses). It records the source in `~/.agents/.skill-lock.json`, which HaryX already reads. Needs Node.js |
| Which skills of a repo | **All, or names typed in.** No `--list` parsing |
| Which agents get it | **Every installed agent, ticked; the user can untick** |
| Panel extras | **Update** and **Remove** for a skill with a recorded source |
| A hand-installed skill | **Adopt**: the user names its repo; HaryX backs the folder up, says whether the repo's copy differs, then reinstalls it through `npx skills` |

Defaults I chose (say if any is wrong):

- Always global scope (`-g`). Project-level skills are out of scope.
- HaryX never guesses a source. A GitHub link found in the skill's `SKILL.md` or README may pre-fill
  the Adopt field, never more: of the owner's 85 hand-installed skills, 16 mention a GitHub repo and
  most of those name a tool the skill talks about, not where it came from.
- `npx skills` output is shown as is, never parsed: it is a third-party tool whose text changes.

## What `npx skills add` does to a folder that is already there

Checked 2026-12-15 (`skills@latest`, throwaway `HOME`, `--agent claude-code`): it **replaces the
folder without asking**. A hand-edited `SKILL.md` and an extra file in `~/.claude/skills/impeccable`
were both gone afterwards; the lock gained `impeccable` with `source: pbakaus/impeccable`. With one
agent it copies straight into that agent's folder; with several it writes `~/.agents/skills/<name>`
and links each agent to it.

So Adopt and Update back the folder up before running it, every time, and Adopt says beforehand
whether the repo's copy differs from the one on disk.

## The user-facing flow

**See where a skill comes from.** In the This machine table the user selects a skill. When the lock
records a source, the side panel shows **From** (as today) and **Install command**,
`npx skills add Leonxlnx/taste-skill --skill gpt-taste -g -y`, with a Copy button, plus **Update**
and **Remove…**.

**Install.** **Install skill…** above the table opens a sheet: a source (`owner/repo` or a GitHub
URL), an optional list of skill names (empty means all), and a checkbox per installed agent, all
ticked. Install opens the install window the apps already use for Gemini CLI; it streams the output
and, when it ends, the table reloads. Without Node.js the window says so, in the words the Gemini
install uses.

**Update.** Re-installs that one skill from its recorded source into the agents that have it. The
folder is backed up first; the window names the backup.

**Remove.** A confirmation names every agent that loses the skill (a linked skill goes from all of
them at once), then `npx skills remove`.

**Adopt.** For a skill with no recorded source the panel says **No recorded source** and offers
**Set source…**. The user types the repo (pre-filled when the skill links to one). HaryX fetches
the repo's copy into a throwaway folder and compares it with the one on disk:

- same: "The repo's copy matches yours." Adopt.
- different: "The repo's copy differs from yours. Adopting replaces it, and any changes you made;
  yours is kept at <backup>." Adopt.
- the repo has no skill of that name: nothing changes, and the sheet says so.

A skill another installer manages (it comes from a plugin, or is built in) shows neither Set
source nor Update: two managers for one folder would undo each other.

**When it fails.** No Node.js: the Gemini install's message. A source that is not `owner/repo`, an
`owner/repo@skill`, or an `https://` git URL: refused before anything runs. `npx skills` exits
non-zero: the window shows its output and the exit code; the backup is named.

## The contract

`haryx ai profile agents --json`, per item, one new field:

```json
{ "kind": "skill", "name": "gpt-taste", "origin": "Leonxlnx/taste-skill",
  "install": "npx skills add Leonxlnx/taste-skill --skill gpt-taste -g -y" }
```

`install` is present exactly when `origin` is. Both apps read it; neither builds the line itself.

New verbs under `haryx ai profile agents`:

| Verb | Runs | Notes |
|---|---|---|
| `install <SOURCE> [--skill N]... [--to AGENT]...` | `npx skills add <SOURCE> -g -y [--skill N...] [--agent A...]` | No `--to`: every installed agent |
| `update <NAME>` | backup, then `npx skills add <origin> --skill <NAME> -g -y --agent <agents that have it>` | Refused without a recorded source |
| `remove <NAME> --yes` | `npx skills remove <NAME> -g -y` | Refused without `--yes` or without a recorded source |
| `adopt <NAME> <SOURCE> [--dry-run \| --yes]` | dry run: fetch into a throwaway home, compare hashes; `--yes`: backup, then install into the agents that have it | `--dry-run --json` gives `{ "same": bool, "backup": null }`, `--yes --json` gives the backup path |

Rules shared by all four:

- **The source is checked before anything runs**: `owner/repo`, `owner/repo@skill`, or `https://`
  + host + path, from `[A-Za-z0-9._/@:-]` only, never starting with `-`. On Windows `npx` is
  `npx.cmd`, which runs through `cmd.exe`; this check is what keeps a source from being a command.
  The same rule applies to skill names.
- `npx` is run with an argument list, never through a shell of HaryX's own.
- Agent names are mapped to `npx skills`' names: `copilot` → `github-copilot`; the rest are checked
  against `npx skills`' agent list when task 2 is built.
- Backups go into HaryX's backup folder, one per run, named for the skill and the time.
- The throwaway home for Adopt's compare sets `HOME` and `USERPROFILE` (`npx skills` reads
  `os.homedir()`), installs for `claude-code` only (a plain copy) and hashes it with the folder hash
  the inventory already uses.

## Tasks

| # | Surface | Change | Proof | Order |
|---|---|---|---|---|
| 1 | CLI | `lock_origins` keeps `source`; each skill with one gets `install` in `--json` and the text listing | `skills.rs` tests: a lock entry gives the line, no entry none | independent |
| 2 | CLI | `install` verb: source and name checks, agent mapping, finding `npx` beside npm the way `gemini/install.rs` finds npm, run, exit code passed through | Parser tests; refused sources (`-x`, `a/b;rm`, `a/b&&x`, spaces); mapping; argv | after 1 |
| 3 | CLI | `update` and `remove` verbs; the backup helper | argv for each; no source refused; remove without `--yes` refused; backup written before the run (fake `npx` on `PATH`) | after 2 |
| 4 | CLI | `adopt`: dry-run compare in a throwaway home, `--yes` backs up then installs; the optional pre-fill read from `SKILL.md`/README | Compare same and different with a fake `npx` that writes a folder; backup kept; plugin and built-in skills refused | after 3 |
| 5 | macOS | Panel: Install command + Copy, Update, Remove… (confirm), Set source… (dry run, then confirm). Install skill… sheet. `ToolInstall` gains a case carrying its arguments. Reload after each | `swift test`: argv per action; decoding `install` | after 4 |
| 6 | Windows | The same panel, dialogs and install-window case | `npm test` (argv, parsing); `cargo test` in `src-tauri` for the new `Tool` case | after 4, alongside 5 |
| 7 | Docs | `CHANGELOG.md`, `docs/roadmap.md`, `docs/user-guide.md`, CLI help examples; this file's status | Read through | last |

Checks per commit, on every surface it touches:

- CLI: `cargo fmt --check && cargo clippy && cargo test` in `cli/`.
- macOS: `swift build && swift test` in `apps/macos`.
- Windows: `npm run check && npm test`, `cargo test` in `apps/windows/src-tauri`.

At the end: install the DMG (never `build.sh --install`), then on this Mac install a skill from
`Leonxlnx/taste-skill` that is not already here, update it, remove it, and adopt a copy of a
hand-installed skill in a throwaway home. The owner's real `~/.agents` and agent folders are only
touched by the install/update/remove of that one new skill, which is removed again. Windows: unit
tests here, the dialogs tried by the owner on a Windows machine.

## Risks

- **Data loss**: `npx skills add` replaces a folder silently. Covered by the backup in Update and
  Adopt and by Adopt's compare; Install of a name that already exists as a hand-installed folder is
  refused with "use Set source… instead", so the plain Install never replaces one.
- **Command injection on Windows** through `npx.cmd`: covered by the source and name check, tested.
- **`npx skills` changes its flags**: HaryX passes only `add`/`remove` with `-g -y --skill --agent`,
  which the tool's own messages also print; output is not parsed.
- `npx skills` prints a third-party security rating (Snyk) during an install; HaryX shows it with
  the rest of the output and does not act on it.

## Out of scope

MCP servers and plugins (plugins already install through profiles); project-level skills; picking
skills from a list of a repo's contents; HaryX keeping its own record of sources apart from the lock;
automatic source detection.
