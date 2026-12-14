# Second brain — plan

Status: **planned**, 2026-12-14, awaiting approval. Nothing built.

A second brain is an Obsidian vault kept in a private GitHub repository, synced both ways on every
machine that runs HaryX. Obsidian, local AI agents, cloud agents and GitHub web edits all write to
it; HaryX does the syncing. The vault folder is always the user's choice; for the first one the
owner will pick `~/Documents/Personal Vault` on their Mac, pushed to a new private repository
`conghai20/second-brain`.

It ships on the CLI, the macOS app and the Windows app together (`CLAUDE.md`).

Owner's decisions (2026-12-14):

| Question | Decision |
|---|---|
| Devices | **Every machine running HaryX** (macOS, Windows, Linux). No mobile |
| Who writes besides Obsidian | **AI agents and scripts** (local and in the cloud) and **GitHub web edits** |
| Attachments | **All kinds**: images, PDFs, recordings. Git LFS |
| Which vault | **The user chooses the folder** on every machine, in a folder picker. HaryX never suggests, pre-fills or creates a default path. The owner will pick `~/Documents/Personal Vault` |
| Opening Obsidian | **A quick Open in Obsidian button** on the Second brain page, the menu bar panel and the tray flyout, plus `haryx brain open` |
| Where it lives | **In HaryX**, not a one-off setup outside it |
| GitHub auth | **The WeCoAp GitHub sign-in when the user has one**, then the `gh` CLI login, then a pasted fine-grained token |
| Sync the token between machines | **Yes**, end-to-end encrypted like API keys |
| Two edits to one note | **Git conflict markers** in the note |
| AI agents | **Linked in v1**: every installed agent is told where the vault is and how to write to it |

## What the user sees

On the first machine the user opens **Second brain** in the dashboard (or runs `haryx brain init`),
chooses the vault folder with **Choose folder…** (the field starts empty, and Set up stays disabled
until a folder is chosen), enters the repository, and signs in to GitHub if HaryX does not already
have a way in. HaryX turns the folder into a git repository with LFS for attachments, writes the
`.gitignore`, `.gitattributes` and `AGENTS.md`, pushes, and from then on syncs every two minutes in
the background, whether Obsidian and the HaryX app are open or not.

Every other machine signed in to the same HaryX account learns the repository through sync and
offers **Set up your second brain from `conghai20/second-brain`?** The user chooses where it goes
with the same picker, again with nothing pre-filled, since folders differ per machine; HaryX clones
into it. The synced token (or the WeCoAp GitHub link) means no second sign-in.

Once set up, **Open in Obsidian** is one click away on the Second brain page, the menu bar panel
and the tray flyout. It opens the vault in Obsidian, or tells the user how to add it when Obsidian
does not know the folder yet.

A note changed in two places at once gets Git's conflict markers on the machine that pulled second.
HaryX notifies, lists the note on the Second brain page, and **holds that machine's pushes** until
the markers are gone, so the markers never reach the other machines. Every other edit on that
machine keeps being committed locally and goes out with the resolution.

When sync fails for a reason the user can act on (GitHub sign-in gone, LFS quota full, git missing),
the page says so with a button that fixes it, and the app notifies after three failures in a row.

Local agents (Claude Code, Codex, Gemini CLI, Antigravity) get a `second-brain` skill that tells
them where the vault is and the rules for writing to it. Cloud agents read the same rules from
`AGENTS.md` at the root of the vault.

## Why HaryX syncs, not the Obsidian Git plugin

The plugin only runs while Obsidian is open. Local agents write to the folder when it is not, and
two programs committing to one working tree race each other. Obsidian stays a plain editor.
`haryx brain doctor` warns when `.obsidian/plugins/obsidian-git` is present.

Also rejected: a separate script or launchd job outside HaryX (the owner wants it in HaryX, and it
would not reach the other machines or the apps), and `merge=union` for Markdown (silently
interleaves lines and corrupts note properties).

## The contract

`haryx brain status --json`, fixture `packages/contracts/haryx/brain-status.json`, before any code:

```json
{
  "configured": true,
  "path": "/Users/me/Documents/Personal Vault",
  "repo": "https://github.com/conghai20/second-brain.git",
  "branch": "main",
  "state": "synced",
  "last_sync_at": "2026-12-14T09:12:03Z",
  "ahead": 0,
  "behind": 0,
  "conflicts": [],
  "auth": "wecoap",
  "schedule": "on",
  "agents_linked": ["claude", "codex"],
  "lfs_bytes": 52428800,
  "obsidian": "registered",
  "error": null
}
```

- `state`: `synced` · `syncing` · `conflict` · `paused` · `error` · `not-configured`.
- `conflicts`: vault-relative paths that still hold markers.
- `auth`: `wecoap` · `gh` · `token` · `none`.
- `obsidian`: `registered` (the vault is in Obsidian's vault list) · `not-registered` (Obsidian is
  installed but has never opened this folder) · `not-installed`.
- `error`: `null` or `{ "kind": "auth" | "lfs-quota" | "git-missing" | "lfs-missing" | "network" | "other", "message": "…" }`.

## CLI (`cli/`)

New top-level `haryx brain` (it is not an AI-account command, so not under `haryx ai`):

| Command | Does |
|---|---|
| `brain init <path> --repo <url>` | `<path>` is required; there is no default. It must exist, or its parent must (to clone into a new folder). A non-empty folder that is a different git repository is refused. Folder without `.git`: `git init`, add the remote, first commit, push. Empty folder: clone. Writes `.gitignore` (`.obsidian/workspace*.json`, `.trash/`, `.DS_Store`, `Thumbs.db`), `.gitattributes` (LFS for png, jpg, jpeg, gif, webp, heic, svg excluded, pdf, mp3, m4a, wav, ogg, mp4, mov, webm, zip) and `AGENTS.md`. Sets `brain.repo` and `brain.path` |
| `brain sync` | One sync (below). The scheduled task runs this |
| `brain open` | Opens the vault in Obsidian (below) |
| `brain status [--json]` | The contract above |
| `brain schedule on\|off` | The background sync, every 120 s |
| `brain pause` / `resume` | Stop syncing without removing anything |
| `brain auth [--token -]` | Shows which way in is used; `--token -` reads a pasted token on stdin into the keychain |
| `brain agents on\|off` | Links or unlinks the `second-brain` skill in every installed agent |
| `brain doctor` | git, git-lfs, auth, remote reachable, Obsidian Git plugin present |
| `brain git-credential <op>` | Git credential helper protocol; set on the vault repository only |

Code in `haryx-core::brain` (`mod.rs`, `sync.rs`, `auth.rs`, `scaffold.rs`, `agents.rs`). Git is
the **system `git` binary** through `std::process::Command`: no libgit2, and LFS filters and
credential helpers behave as they do for the user. `brain doctor` names a missing git or git-lfs
and how to install it per OS (Git for Windows ships LFS).

### One sync

1. Take `<vault>/.git/haryx-brain.lock` (`fs4`). A second sync exits at once.
2. **Merge in progress** (`MERGE_HEAD` exists): scan the conflicted paths for marker lines
   (`^<<<<<<< `, `^=======$`, `^>>>>>>> `). Any left: state `conflict`, stop. None left:
   `git add -A`, `git commit --no-edit`, go on.
3. `git add -A`; commit if anything is staged: `<machine name>: <ISO time>`.
4. `git fetch`. If behind: `git merge --no-edit origin/<branch>` (merge, not rebase: one
   conflict state to resume from, no rewritten history).
   - Conflict in a text file: Git's markers stay in the file. State `conflict`, notify, stop
     before pushing.
   - Conflict in a binary or LFS file (markers cannot exist there): keep the remote one under its
     name, save the local one as `<name> (conflict <machine> <date>).<ext>`, add both. The only
     place a copy is made.
5. `git push`. Rejected because the remote moved: back to 4, at most three times.
6. Record `last_sync_at` or the error in `<store>/brain/state.json`.

The git commands run with `GIT_TERMINAL_PROMPT=0` and a timeout, so a scheduled sync never hangs on
a prompt.

### Settings and sync between machines

- `brain.repo`: an ordinary `haryx config` key, so the existing settings sync carries it. That is
  how other machines know to offer the setup.
- `brain.path`, `brain.paused`, `brain.schedule`: added to `LOCAL_ONLY_SETTINGS`.
- **The pasted token** syncs as a new `credential` row kind, end-to-end encrypted like API keys.
  The `gh` token is gh's own and is never copied; the WeCoAp link is read fresh on each machine.

### Auth

The vault repository's own `.git/config` gets `credential.helper` reset to empty, then
`!"<haryx exe>" brain git-credential`. The user's global helpers (and WeCoAp push credentials)
are untouched. Every sync rewrites the exe path if it moved (a reinstalled app, a new Homebrew
prefix). The helper answers with the first way in that works:

1. **WeCoAp GitHub link**: `GET https://sso.wecoap.com/realms/wecoap/broker/github-repo/token`
   with the HaryX access token (server work below).
2. **`gh`**: `gh auth token --hostname github.com`, when gh is installed and signed in.
3. **Pasted token**: from the keychain (`keychain.rs`), synced from another machine or pasted here.

### Opening Obsidian

`brain open` (and the apps' buttons, which run it) reads Obsidian's own vault list,
`obsidian.json` in Obsidian's config folder (macOS `~/Library/Application Support/obsidian/`,
Windows `%APPDATA%\obsidian\`, Linux `~/.config/obsidian/`), read only:

- **Registered**: opens `obsidian://open?path=<vault>` with the OS opener (`open`,
  `explorer`/`ShellExecute`, `xdg-open`).
- **Not registered**: launches Obsidian and says to use **Open folder as vault** on the chosen
  folder; the apps show that line beside the button. HaryX never writes `obsidian.json`: it belongs
  to Obsidian and is rewritten by it while running.
- **Not installed**: the button becomes **Get Obsidian** (obsidian.md/download); the CLI prints the
  same link.

### Background schedule

wake's agent (`wake/agent.rs`: a launchd plist on macOS, `schtasks /XML` on Windows) is generalised
to take a label, interval and command, and `brain schedule` installs `com.haryx.brain` running
`haryx brain sync` (Windows: `haryxw.exe`, no console window) every 120 s. **Linux has no
installer**, as for wake: `brain schedule on` prints a systemd user timer and a crontab line to
paste. Written in `CHANGELOG.md` as an exception.

### AI agents

`brain agents on` writes one `second-brain` skill under `<store>/brain/skill/second-brain/` and
links it into every installed agent's own skill root through `agents/share/skill.rs` (symlink,
junction on Windows, copy where neither works). The skill holds **no machine path**: it tells the
agent to run `haryx brain status --json` and read `path`. So the same skill is right on every
machine, and a setup profile that carries it applies cleanly elsewhere.

The skill and `AGENTS.md` say:
- read and search anywhere in the vault;
- write new notes under `inbox/`, named `YYYY-MM-DD <title>.md`; edit an existing note only when
  asked to;
- never touch `.obsidian/`, never rewrite a note's properties block, never commit or push (HaryX
  syncs);
- attachments go in `attachments/`.

Agents with no skill folder (per `agents::spec::skill_roots`) are listed as skipped, with the
reason, in `brain agents on` and on the page.

## Server and realm (WeCoAp SSO)

The realm's `github` sign-in asks GitHub for the email only and is shared with AR Onion and later
products, so it stays as it is. Instead:

- A second GitHub identity provider, alias **`github-repo`**: **Store tokens** on, **hidden on the
  login page**, `trustEmail` off (A9), scope chosen by task 0.
- The `haryx` client's users get the `broker` client's **`read-token`** role.
- HaryX links it on demand, from `brain auth` or the page's **Use my WeCoAp GitHub** button, by
  client-initiated account linking (`kc_action=idp_link:github-repo`), in the browser, like
  `haryx login`.

The realm is owner-run from `deploy/` (local only). The HaryX API needs no change.

## macOS app (`apps/macos/`)

- **Second brain** page in the dashboard, in the shared settings-style layout. **Open in
  Obsidian** is the page's primary button, at the top beside the state. Below: last sync,
  ahead/behind, way in, LFS size; conflicts listed with Show in Finder and Open in Obsidian (that
  note); Sync now, Pause, Background sync on/off, Link AI agents on/off; errors with their fix
  button.
- Not configured: the setup form, or the **Set up from `<repo>`** offer when `brain.repo` arrived
  by sync. Both start with an empty folder field and a **Choose folder…** button (`NSOpenPanel`,
  folders only, Create Folder allowed, as `ProfilesPane` already does); Set up is disabled until a
  folder is chosen.
- Menu bar panel: one row with the state, an **Open in Obsidian** button and Sync now.
- Notifications: new conflict, three failed syncs in a row, sign-in needed.
- Reads `haryx brain status --json` on page open, on panel open and every 30 s while visible.

## Windows app (`apps/windows/`)

The same page, a tray flyout row (state, **Open in Obsidian**, Sync now) and the same
notifications, in the same layout and order as macOS. The folder picker is the Tauri dialog plugin
(`open({ directory: true })`; `dialog:allow-open` is already granted), with the same empty field and
disabled Set up. Show folder opens Explorer.

## Tasks

| # | Task | Surface | Proof |
|---|---|---|---|
| 0 | **Spike**: GitHub as a Keycloak 26.8 broker with stored tokens. An OAuth app's `repo` scope reaches every private repository of the user; a GitHub App's user tokens can be limited to chosen repositories but expire in 8 h. Find which one `broker/<alias>/token` serves usefully, and whether Keycloak refreshes it. Decide the scope | realm | a written result in this plan, before task 7 |
| 1 | Contract fixture `brain-status.json` | contracts | `cargo test` contract check |
| 2 | `haryx-core::brain` scaffold and init, with `<path>` required and the refusals above | CLI | `cargo test` with a temp folder and a local bare repo; init without a path or into another repository fails |
| 3 | `brain sync`, including markers, the held push, resuming after the markers go, binary conflict copies, push retry | CLI | `cargo test` with two clones of one bare repo, a forced text conflict and a forced LFS conflict |
| 4 | Auth chain and `git-credential` helper; `gh` and keychain ways in; token as a `credential` sync row | CLI | `cargo test` (fake gh, fake keychain), helper protocol round trip |
| 5 | Generalised scheduler, `brain schedule`; Linux text | CLI | `cargo test` for the plist, the task XML and the Linux lines |
| 6 | `brain agents on/off`, skill text | CLI | `cargo test` against a temp home with two agents installed |
| 6b | `brain open` and the `obsidian` status field: read `obsidian.json` per OS, the three cases | CLI | `cargo test` with fixture `obsidian.json` files (registered, other vaults only, missing) |
| 7 | WeCoAp `github-repo` link (realm steps in `deploy/`, client link flow, broker token read) | realm, CLI | one real link and one real push from this Mac |
| 8 | Parser, help, `--json`; `cargo fmt --check`, `clippy` | CLI | `cargo test` |
| 9 | macOS page (folder picker, Open in Obsidian), panel row, notifications | macOS | `swift build`, `swift test`; installed from the DMG and checked on screen: Set up disabled until a folder is chosen, Open in Obsidian in all three Obsidian states |
| 10 | Windows page (folder picker, Open in Obsidian), flyout row, notifications | Windows | `npm run check`, `npm test`, `cargo test` in `src-tauri` |
| 11 | User guide, landing guide, `CHANGELOG.md`, roadmap | docs | — |
| 12 | First real use: choose `~/Documents/Personal Vault` in the picker and init it to `conghai20/second-brain`, then clone on a second machine | all | an edit on each side reaches the other; a conflict shows markers and holds the push |

Tasks 2–6 build on 1 and on each other's module; 9 and 10 depend on 8 and can run side by side.

## Risks

- **Markers break a note until fixed.** A conflicted note's properties block and its rendering in
  Obsidian are broken until the user removes the markers. The owner chose this over conflict
  copies; holding the push keeps it to one machine.
- **A synced token reaches the repository from every machine.** A lost machine means revoking the
  token on GitHub; `brain auth` says so. A fine-grained token limited to the one repository is what
  the paste prompt asks for.
- **The WeCoAp link may mean a broad GitHub token stored in Keycloak.** An OAuth app cannot be
  limited to one repository, so `repo` reaches all of them, and anyone holding a HaryX access token
  with `read-token` could read it. Task 0 decides between that and a GitHub App; if neither is
  acceptable, the WeCoAp way in is dropped and `gh` and the token remain.
- **LFS costs money past GitHub's free allowance**, and recordings fill it fast. `brain status`
  shows the LFS size; `error.kind = lfs-quota` when GitHub refuses.
- **Agents still edit notes they should not.** The skill and `AGENTS.md` are instructions, not a
  lock; Git history is the undo.
- **Large first clone** on a new machine with many recordings. LFS fetches on checkout; the page
  shows progress text from git.

## Out of scope

- Mobile (Obsidian Git on iOS/Android, Working Copy).
- Sync backends other than GitHub (Obsidian Sync, Syncthing, GitLab).
- Encrypting the repository's contents (git-crypt).
- Several vaults: one second brain per HaryX account.
- Adding the vault to agents' permission lists (Claude Code `additionalDirectories` and the like).
- A sync on every file change: two-minute ticks plus Sync now.
- HaryX web: no second-brain screen.
