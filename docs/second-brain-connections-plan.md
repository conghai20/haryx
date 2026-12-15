# Second brain: Notion and Excalidraw — plan

> **2026-12-15:** the owner removed Excalidraw (Excalidraw+ sync and excalidraw.com links). Only
> the Notion connection and the drawings-never-get-markers rule remain. The Excalidraw sections
> below are kept as the record of what was planned.

Status: **approved 2026-12-14, built; changed 2026-12-15 (see "Change: the whole vault")** (tasks 1–12; task 0 spike replaced by doc research, task 13 first real use waits on the owner's tokens). Builds on the shipped second brain
(`docs/second-brain-plan.md`, 0.4.0).

The owner wants the second brain to cover Notion and Excalidraw as well as Obsidian:

- **Notion**: Notion and the Obsidian vault both hold the second brain, and HaryX keeps them in
  step both ways. An edit in Notion reaches the vault (and so GitHub, every machine, every agent);
  an edit in the vault reaches Notion.
- **Excalidraw**: drawings in the vault (Obsidian's Excalidraw plugin and plain `.excalidraw`
  files) sync safely, and drawings from excalidraw.com come in too: share links on the free site,
  and a two-way sync with an Excalidraw+ workspace.

It ships on the CLI, the macOS app and the Windows app together (`CLAUDE.md`).

## The shape

The vault in GitHub stays the single place every machine and agent works from. Notion and
Excalidraw+ are **connections**: each is mirrored into one folder of the vault and kept in step
with it by HaryX.

```
Notion root page  ⇄  <vault>/notion/        ⇄ git ⇄ every machine, every agent
Excalidraw+       ⇄  <vault>/excalidraw/    ⇄ git ⇄ …
```

One sync tick (`haryx brain sync`, every two minutes, under the existing lock) becomes:

1. Commit local edits, fetch, merge (as today). Stop on conflict markers, as today.
2. For each connection this machine runs: pull remote changes into its folder, push folder changes
   out, commit the result as `<machine>: notion <ISO time>`.
3. Push.

Doing the connection step after the merge means it always sees every machine's vault edits, and
its own writes reach the other machines in the same tick.

### One machine runs each connection

Two machines talking to Notion at once would both create a page for the same new note. So each
connection names the machine that runs it (`brain.notion.machine`, a synced `haryx config` key):
the machine that connected it, changeable with **Run on this machine** in the apps or
`haryx brain notion run-here`. The other machines get Notion's changes through git like any other
edit, and their vault edits reach Notion on the runner's next tick. When the runner has not
synced for 24 h the apps on other machines say so and offer **Run on this machine**.

Rejected: a lease row on the HaryX server (more moving parts for a choice that rarely changes);
running everywhere with de-duplication by title (wrong on renames).

### The map

`<vault>/.haryx/notion.json`, committed, so a new runner continues where the last one stopped:

```json
{
  "root": "1f2e…",
  "base": "<commit sha of the last connection step>",
  "cursor": "2026-12-14T09:12:03.000Z",
  "pages": {
    "1f2e…": { "path": "notion/Projects/HaryX.md", "edited": "2026-12-14T09:10:00.000Z" }
  }
}
```

The note itself carries nothing extra: no ids in the properties block, so the user's notes stay
clean and the agent rule "never rewrite a note's properties block" still holds for agents.

## Notion

### Connecting

Notion's own sign-in for an outside app is a public integration with OAuth, which needs a client
secret on a server. The first version uses an **internal integration token** instead:

1. `haryx brain notion connect` (or **Connect Notion** in the apps) opens
   `https://www.notion.so/profile/integrations`, says to create an integration with read content,
   update content and insert content, and to share the root page with it (••• → Connections).
2. The user pastes the token and the root page's link. HaryX checks both
   (`GET /v1/pages/<id>`), stores the token in the keychain and syncs it as a
   `provider-credential` row with `provider: "notion"`, like the GitHub token.
3. First pull: every page under the root becomes a note under `notion/`, child pages as folders.

An existing vault folder can be the start instead (`--from-vault notion/`): its notes become pages
under the root. Both non-empty: refused for the first version; connect to an empty side.

OAuth through WeCoAp (a `notion` broker like `github-repo`) is the later step, in the roadmap.

### Reading Notion

- **What changed**: `POST /v1/search` filtered to pages, sorted by `last_edited_time` descending,
  paged until a page is older than `cursor`; kept only when under the root (parent chain from the
  map). Cheap on a quiet workspace: one request a tick.
- **Content**: `GET /v1/pages/<id>/markdown?markdown_version=v2` (Notion-flavoured Markdown).
  `truncated: true` or `unknown_block_ids` mark the note **pull-only** (listed in the status):
  HaryX writes it to the vault but never pushes it back, since a full replace would drop what the
  Markdown could not hold.
- **Title** becomes the file name (made safe for both file systems; a clash gets ` (2)`).
  A rename in Notion is a `git mv`.
- **Files and images**: Notion's file URLs expire, so files are downloaded into
  `attachments/notion/` (LFS) and the note links them there.
- **Trashed page**: the note is deleted (git keeps it).

### Writing to Notion

From `git diff --name-status <base>..HEAD -- notion/`:

- **Changed note**: `PATCH /v1/pages/<id>/markdown` with `replace_content`.
- **New note**: `POST /v1/pages` with `markdown` under the parent the folder maps to.
- **Deleted note**: the page moves to Notion's trash (`in_trash: true`), never deleted for good.
- **Moved note**: the page's parent changes.
- **Attachments** a note links that are not yet in Notion: Notion's file upload API.

### Both sides changed

The same page edited in Notion and in the vault since `base`: HaryX three-way merges with
`git merge-file`, using the note at `base` as the common ancestor. Clean merge: written to both
sides. Conflict: the markers go in the vault note, its push to Notion is held, and the brain shows
`conflict` exactly as for a git conflict. When the markers are gone the merged note goes to
Notion on the next tick.

### Databases

A database under the root becomes a folder, one note per row, with the row's properties as the
note's properties block (written by HaryX, so the agent rule stands). Text, number, select,
multi-select, date, checkbox, URL, email and phone go both ways. Formula, rollup, relation,
people, files, created/edited by and time are written to the note and never pushed back; editing
them in the vault changes nothing in Notion, and `brain doctor` says so.

### Limits

- Notion allows about three requests a second per integration. HaryX keeps under it and honours
  `429` and `Retry-After`. A first pull of a large workspace takes several ticks; the status shows
  `importing` with a page count.
- A page over Notion's write limits (5,000 blocks on create) stays pull-only, listed.
- No live updates: changes arrive on the next tick (two minutes), or Sync now. Webhooks would need
  a public endpoint; out of scope.

## Excalidraw

### Drawings already in the vault

The Obsidian Excalidraw plugin keeps a drawing in `<name>.excalidraw.md`, with the scene as
compressed JSON in the note. A text merge of two edits puts conflict markers inside that block and
the drawing no longer opens. So:

- `.gitattributes` gains `*.excalidraw.md merge=binary` and `*.excalidraw merge=binary`.
- `is_binary` in `brain/sync.rs` also treats a path whose `merge` attribute is `binary` (or unset)
  as binary, so a drawing changed on two machines keeps both copies (`<name> (conflict <machine>
  <date>).excalidraw.md`), the way images already do.
- The agent rules gain: new drawings go in `drawings/` as plain `.excalidraw` JSON (Excalidraw's
  documented scene format), which the plugin opens; never edit an `.excalidraw.md` file's drawing
  block.

### excalidraw.com share links (free site)

The free site keeps drawings in the browser; the only way out is a share link
(`https://excalidraw.com/#json=<id>,<key>`). Its scene sits encrypted at
`https://json.excalidraw.com/api/v2/<id>`, and the key never leaves the link.

- `haryx brain excalidraw import <link> [--name <name>]`: fetch, decrypt (AES-GCM with the key from
  the link), save `drawings/<name>.excalidraw`. The apps: **Import Excalidraw link…** on the
  Second brain page.
- `haryx brain excalidraw share <file>`: the reverse, prints a new share link (same encryption, so
  the server never sees the drawing).

One-shot both ways: the free site has no account to sync with.

### Excalidraw+ workspace

Excalidraw+ (paid) has a REST API with an API key: collections, scenes, scene content
(`GET`/`PUT /scenes/<id>/content`). It is a connection like Notion, with its own runner machine,
map (`.haryx/excalidraw.json`) and folder (`excalidraw/<collection>/<scene>.excalidraw`). A scene
changed on both sides keeps both copies (scene JSON cannot be text-merged); the vault copy goes up
as a new scene named `<scene> (conflict <machine> <date>)`.

## The contract

`brain-status.json` gains `connections`:

```json
"connections": {
  "notion": {
    "connected": true,
    "root": "HaryX second brain",
    "machine": "mac-mini",
    "runsHere": true,
    "state": "synced",
    "lastSyncAt": "2026-12-14T09:12:03Z",
    "pages": 412,
    "pullOnly": ["notion/Meetings/2026-12-01 Sprint.md"],
    "error": null
  },
  "excalidraw": { "connected": false }
}
```

`state`: `importing | synced | conflict | error | waiting` (`waiting`: another machine runs it).
`error.kind` adds `notion-auth`, `notion-access` (root page not shared), `excalidraw-auth`,
`rate-limited`. The fixture changes first, before any code.

## CLI (`cli/`)

New modules under `haryx-core::brain`: `connection.rs` (the tick step, runner, map, the three-way
merge), `notion.rs` (API client, Markdown and property mapping), `excalidraw.rs` (share-link crypto,
Excalidraw+ client). HTTP through the client the providers already use.

```
haryx brain notion connect [--token <t>] [--root <link>] [--from-vault <folder>]
haryx brain notion disconnect | run-here | status
haryx brain excalidraw import <link> [--name <n>]
haryx brain excalidraw share <file>
haryx brain excalidraw connect [--key <k>] [--collection <name>] | disconnect | run-here
```

Disconnect stops syncing and keeps every note; nothing is deleted on either side.

## macOS and Windows apps

Same layout and order on both. The Second brain page gains a **Connections** group below sync:

- **Notion**: Connect (token and root link sheet, with the steps above and an "Open Notion
  integrations" button), then state, last sync, page count, "Runs on `<machine>`" with **Run on
  this machine**, pull-only notes (Show in Finder / Explorer), Disconnect.
- **Excalidraw+**: the same row with an API key.
- **Import Excalidraw link…** button, and on a drawing in the conflicts list, **Show both**.
- Notifications: Notion sign-in needed, root page no longer shared, runner silent for 24 h.

## Tasks

| # | Task | Surface | Proof |
|---|---|---|---|
| 0 | **Spike** with a real Notion workspace and an Excalidraw+ trial: current `Notion-Version`; does `replace_content` keep `<unknown>` blocks or drop them; property round trip for each type; file upload API; search cost on 1,000 pages. Excalidraw+: base URL, auth header, which plan has the API, a scene's `updatedAt`/version field. json.excalidraw.com v2 format (decrypt one real link) | — | results written in this plan before task 3 |
| 1 | Contract: `connections` in `brain-status.json` | contracts | `cargo test` contract check |
| 2 | Excalidraw in the vault: `.gitattributes` lines, `is_binary` reads `merge`, agent rules | CLI | `cargo test`: two clones, both edit one `.excalidraw.md`, both copies kept and the drawing's JSON intact |
| 3 | Connection step in the tick: runner, map, base/cursor, commit | CLI | `cargo test` with a fake connection |
| 4 | Notion client, pages ⇄ notes, renames, moves, trash, files | CLI | `cargo test` against a recorded fake Notion server |
| 5 | Three-way merge and held push for Notion | CLI | `cargo test`: same page edited on both sides, clean and conflicting |
| 6 | Notion databases ⇄ folders with properties | CLI | `cargo test` per property type |
| 7 | excalidraw.com import/share | CLI | `cargo test` round trip: share then import gives the same scene; one real link from task 0 |
| 8 | Excalidraw+ connection | CLI | `cargo test` against a fake server |
| 9 | Parser, help, `--json`, token sync rows; `cargo fmt --check`, `clippy` | CLI | `cargo test` |
| 10 | macOS Connections group, import button, notifications | macOS | `swift build`, `swift test`; checked on screen from the DMG |
| 11 | Windows Connections group, import button, notifications | Windows | `npm run check`, `npm test`, `cargo test` in `src-tauri` |
| 12 | User guide, landing guide, `CHANGELOG.md`, roadmap | docs | — |
| 13 | First real use: connect the owner's Notion root page to the vault; edit in Notion, in Obsidian, in both | all | each edit reaches the other side; a both-sides edit shows markers and holds the Notion push |

Task 2 is independent and can ship first. 4–8 depend on 3; 10 and 11 on 9 and run side by side.

## Risks

- **Notion Markdown is lossy.** Anything it cannot express makes a note pull-only rather than
  risk a replace that drops it; the user sees the list. Task 0 measures how often.
- **A bad push changes Notion for everyone in the workspace.** Pages go to trash, never deleted;
  the first connect with `--from-vault` shows what it will create and asks.
- **The Notion token reaches every shared page from every machine.** It only sees pages shared
  with the integration; `brain notion connect` says to share only the root.
- **The runner machine is off.** Notion edits wait until it is back or another machine takes
  over; the apps say which machine and for how long.
- **Excalidraw+ API terms and plan.** Unknown until task 0; if the API is not on the owner's plan,
  only the in-vault drawings and share links ship.

## Out of scope

- Notion comments, page permissions, Notion AI blocks, live updates (webhooks).
- Notion OAuth through WeCoAp (roadmap).
- Several Notion roots or workspaces.
- Excalidraw live collaboration rooms (`#room=` links): they hold a session, not a saved drawing.
- Converting between Notion pages and drawings.

## Task 0, from the documentation (2026-12-14)

The owner chose to paste tokens in the apps later, so the spike was done from primary sources
instead of live accounts; task 13 (first real use) checks these against a real workspace.

- **Notion**: `Notion-Version: 2026-12-01`. Markdown API: `GET /v1/pages/{id}/markdown` returns
  `{markdown, truncated, unknown_block_ids}` (unknown blocks as `<unknown>` tags);
  `PATCH /v1/pages/{id}/markdown` with `type: "replace_content"`, `allow_deleting_content: false`
  (child pages and databases protected). `POST /v1/pages` takes `markdown`. Moving a page:
  `POST /v1/pages/{id}/move`. Trash: `PATCH {in_trash: true}`. Databases are data sources
  (`POST /v1/data_sources/{id}/query`). Rate limit 180 requests/min (600 on Business), `429` with
  `Retry-After`.
- **json.excalidraw.com**: `POST /api/v2/post/` → `{id}`, `GET /api/v2/<id>`. Container
  `BE32(1) | BE32(len) | {"version":2,"compression":"pako@1","encryption":"AES-GCM"} | BE32(12) | IV |
  BE32(len) | AES-128-GCM(zlib(BE32(1)|BE32(4)|"null"|BE32(len)|scene))`; key = JWK `k` in the link.
  Checked live: a drawing shared and imported back matched.
- **Excalidraw+**: `https://api.excalidraw.com/api/v1`, `Authorization: Bearer sk-…`; collections,
  scenes (`metadata.sceneVersion`, `updated`), `GET`/`PUT /scenes/{id}/content`; 600 requests/min;
  offset pagination with `hasNextPage`. Public beta, on the paid plan. No trash.

## Change: the whole vault (2026-12-15)

The owner wants HaryX to keep Obsidian and Notion as two views of one set of notes, so people use
whichever tool they like. Notion's root page now mirrors the vault itself, not `notion/`:

- The area is the vault less `AGENTS.md`, `attachments/`, `drawings/`, `excalidraw/`, dot folders
  and `*.excalidraw.md` (`Service::in_area`). A Notion page named like one of those takes a
  numbered name in the vault.
- The first connect no longer refuses when both sides hold notes, and `--from-vault` is gone: the
  first sync merges the two trees, a name on both sides keeps both (the second numbered).
- Paths in the map and `pullOnly` are vault paths (`Meetings/…`, not `notion/Meetings/…`).
- Excalidraw+ keeps its `excalidraw/` folder: scenes are not notes.
