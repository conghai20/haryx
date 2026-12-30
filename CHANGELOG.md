# Changelog

All notable changes to HaryX (the `haryx` CLI and the macOS app) are recorded here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

Each version's section becomes its GitHub release notes (`scripts/release/notes.sh`), so a tag
cannot be released without one. Sections, in this order, only when they have entries:
**Breaking changes** (what you must change, and how), **Added**, **Changed**, **Deprecated**,
**Removed**, **Fixed**, **Security**.

## [Unreleased]

## [0.7.2] - 2026-12-31

### Fixed

- Sync: an account whose browser login on this machine has expired for good ("sign in again") now
  takes the setup token synced from another machine, in place, with its settings and folder
  mappings kept. Before, the dead login blocked the token and the account kept asking to sign in.
  A login that still works is never replaced, an API key never replaces a login, and an account
  with a running `haryx ai run` session, or whose session profile keeps its own conversations, is
  left alone. The fix is in the CLI, which the macOS and Windows apps both use to sync.

## [0.7.1] - 2026-12-30

### Changed

- Second brain: after three failed syncs in a row, the background sync waits longer between tries
  (4 minutes, doubling up to 15) instead of trying every two minutes. **Sync now** and
  `haryx brain sync` never wait.
- Second brain: `*.partial` files (still being written, such as a profile export in progress) are
  not synced. Existing vaults get the `.gitignore` line at their next sync.

### Fixed

- Second brain: a file over 100 MB left in a commit that was never pushed, even one deleted since,
  made HaryX upload the whole vault's pending history up to three times every two minutes, without
  end. It is now found before anything is uploaded, and the error names the file and the command
  that frees the vault. The macOS and Windows apps show it and notify once.
- Second brain: a push GitHub refuses is no longer reported as "another machine kept pushing".
  HaryX tries again only when the repository really has new commits, and otherwise shows GitHub's
  own reason.

## [0.7.0] - 2026-12-23

### Added

- CI secrets for GitLab (`haryx ai ci add --gitlab`, or a gitlab.com URL; a **GitHub / GitLab**
  choice in **Automate › CI secrets** in the macOS and Windows apps): keep a GitLab CI/CD variable
  filled with the setup-token account that has the most quota left, as for GitHub Actions secrets.
  The push runs `glab variable update` (or `set` the first time) with the token on stdin, as a
  masked, raw variable; HaryX keeps no GitLab credential. Projects may sit in nested groups, and
  `--env` takes an environment scope such as `review/*`. GitLab target ids start with `gitlab:`.
- Remove an account from every machine: `haryx ai remove <account> --everywhere`, and the same flag
  on `haryx ai --provider <id> remove`. In the macOS and Windows apps, **Remove** offers **Remove
  from all machines** while sync is on. Your other machines take the account off themselves when they
  next sync, and its synced copy is deleted from the server. An account with a live session is kept
  until the session ends. Adding the account again on any machine ends the removal. Machines on an
  older HaryX keep the account until they update. Without the flag, Remove still forgets the account
  on one machine only.
- HaryX web lists the accounts of every tool (Claude, Codex, Gemini, Antigravity, Grok, GitHub
  Copilot, Zed, Kiro) and the machines that have each one. Every machine now syncs a list of its
  accounts, end-to-end encrypted and without tokens; a machine's other tools show up after it updates
  and syncs. Quota readings on the web are still Claude only.

### Fixed

- Windows: background tasks no longer open a terminal window. The wake and second brain tasks run
  `haryxw`, which has no console, so Windows opened one for each `git`, `claude` or `gh` they
  started. `haryxw` now runs `haryx` with a hidden console that those programs share. Tasks already
  installed need no change. Windows only: macOS and Linux open no window for a background program.
- HaryX web: an account's details slide in from the side and back out, and dialogs and menus animate
  as they open and close. Their animations never ran. With reduced motion on, they appear at once.

## [0.6.1] - 2026-12-22

### Added

- Second brain: scheduled workflows. An applied workflow can run by itself on this machine every
  day at a time, every week on a day at a time, or every 1 to 24 hours, with Claude Code or Codex.
  The background sync runs one that is due; the agent runs read-only, as for **Create with AI**,
  and follows the copy approved on this machine. HaryX saves its answer as a new note in `inbox/`
  (`YYYY-MM-DD <workflow> <machine>.md`, with `type: workflow-run`), which the next sync commits. A run by
  hand: `haryx brain workflow run <name>`, or **Run now** in both apps. CLI:
  `haryx brain workflow schedule <name> --provider claude --repeat weekly --day mon --at 08:00`,
  `--repeat daily --at HH:MM`, `--repeat hours --hours N`, `--off`. `brain workflow list --json`
  gains `schedule`, `nextRun` and `lastRun` per workflow. Both apps set the schedule per workflow
  and show the next and last run. Windows: the background sync task may now run up to 20 minutes.
- CI secrets (`haryx ai ci`, and **Automate › CI secrets** in the macOS and Windows apps): keep a
  GitHub Actions secret (`CLAUDE_CODE_OAUTH_TOKEN`, or `ANTHROPIC_API_KEY` for an API key) filled
  with the setup-token account that has the most quota left, optionally only within a group, or
  pinned to one account. HaryX pushes through the GitHub CLI (`gh secret set`, the token on stdin),
  skips the push when nothing changed, and moves a secret when its account passes its auto-switch
  threshold.
  The apps sync every 5 minutes while there are targets and post a notification when a secret moves.
  Plan: `docs/ci-secrets-plan.md`.

### Fixed

- Teams: the only admin of a team can no longer press Leave. Leave is turned off with the reason
  shown ("make someone else admin first, or delete the team"), on the web and in the macOS and
  Windows apps; before, the server refused only after the confirm. The CLI is unchanged: it has no
  button to turn off and already prints the server's reason.
- HaryX web, Team:
  - A member waiting for approval now sees their own fingerprint, worked out from their sync key
    once sync is unlocked. Until then the page says where else to read it (the HaryX app's Team
    pane, or `haryx team`). The Join page shows the same after asking to join.
  - A member who can't be approved says why beside the row: no key published yet, or a
    fingerprint mismatch.
  - The invite form's errors are HaryX's own, no longer the browser's.
  - Members show relative join times ("Joined 2 days ago", with the exact time on hover).
  - A member without the team key reads "Can't receive shared accounts until an admin opens HaryX".
  - Accepting an email invite from the Team section says "Ask to join", like the Join page, since
    every join waits for an admin.
  - A long email or team name wraps instead of widening the page or the confirm dialog on a phone.
  - Web only: the CLI already prints your fingerprint when you're waiting, and the apps' Team panes
    show it.
- HaryX web: on a phone the import and push commands could push the page wider than the screen;
  each command now scrolls inside its own field. Web only: the CLI has no UI, and the apps lay
  their commands out natively.

## [0.6.0] - 2026-12-21

### Added

- **Second brain workflows** on the CLI, macOS and Windows: steps your AI agents follow in the
  vault, kept as skills in `_workflows/<name>/SKILL.md` so each vault shapes its own.
  `haryx brain workflow list|add|apply|remove|diff`, and a Workflows section on the Second brain
  page. The built-in **reading synthesis** workflow: paste an article or a link and the agent decides
  whether it is worth keeping, says what problem it addresses, what it adds to your notes and what
  it contradicts, links the knowledge notes it touches, and writes one source note; a synthesis
  session merges several sources into knowledge notes once you agree. A workflow reaches a
  machine's agents only after you apply it there, and a later change waits for you to apply it
  again on each machine. Only `SKILL.md` may be in a workflow's folder, and `_workflows/` is never
  sent to Notion.
  - **Create with AI**: `haryx brain workflow generate --provider claude|codex --name <name>
    "<what it should do>"`, and **Create with AI…** in the apps, drafts a workflow in your vault's
    own conventions. Claude Code or Codex runs read-only (no writes, shell, web or MCP servers, and
    none of the vault's own agent settings); HaryX writes the draft, which you read before
    applying. The agent reads your notes, so they go to its provider. Claude Code reads only the
    vault; Codex can read other files too, and a draft that looks like it holds a credential is
    refused. Gemini CLI, Antigravity, Grok, Copilot and Kiro are not offered
    yet: none has a verified read-only run.

- **Kiro accounts** on the CLI, macOS and Windows: `haryx ai --provider kiro` with `add`, `list`,
  `switch`, `login`, `alias`, `remove` and `auto`. One Kiro account switches the Kiro IDE and
  kiro-cli together (kiro-cli's part waits until kiro-cli is installed). Add opens Kiro and waits
  while you sign in there; a switch needs Kiro closed or `--reopen`, and the apps ask "Quit Kiro to
  switch?". Usage: the month's credits and the plan. Auto-switch as for Grok and Copilot, except
  that it never quits an open Kiro: it says once which account it would move to, and switches
  after Kiro is closed. `KIRO_API_KEY` in the environment wins over the saved sign-in (`haryx ai
  doctor` warns). Accounts sync end-to-end encrypted.
  - Windows: kiro-cli's sign-in is looked for in `%LOCALAPPDATA%\kiro-cli`.
  - macOS only: a Kiro row in the desktop widget, because Windows 11 widgets need a packaged app.
  - Cursor is not added: it binds each session to a hardware device key and deletes the old key
    on every sign-in, so a saved account cannot be switched back in.

### Changed

- The `second-brain` skill tells agents to follow the vault's own conventions (its index note and
  `_templates/`) before the `inbox/` default, and every sync brings an older machine's copy of the
  skill up to date. A skill copied (not linked) into an agent's folder carries a `.haryx-skill`
  marker, so a later change of text no longer leaves it looking like someone else's skill.
- HaryX web: the account sheet greys a reading older than a day and starts its read line with
  "Stale", as the account rows do, and colours the last-used account's bars cyan while its
  reading is fresh. Accounts explains what the 5-hour and week figures measure, Privacy names the
  privacy policy by its date instead of "policy of 2026-11-01", and Usage marks days with quota
  readings but no tokens with a dash and says what the "Not attributed to an account" row is. Web
  only: the macOS and Windows apps fetch usage themselves and already say how old it is.

### Fixed

- A token or login you put in place of a refused one is checked at once. Before, the old
  credential's error and retry wait came back from the usage your machines share, so the account
  kept reading "Usage unavailable" for up to 20 minutes before the new credential was tried. A
  wait another machine sets after the change still holds.
- When two machines hold different setup tokens or API keys for one account, sync keeps the one
  set last. Before, it went by when each machine's account file last changed, so switching
  accounts or renaming one could push an older token over the one you had just set on another
  machine. A token set before this release counts as older than any set after it.

## [0.5.3] - 2026-12-16

### Changed

- **Synced profiles can be up to 1 GB, and live in SeaweedFS.** Profile files moved out of the
  HaryX Postgres into a SeaweedFS object store on the HaryX server. `haryx sync profile push` (and
  "Upload to Sync" in both apps, which run it) encrypts the export to a file beside it while
  streaming, then uploads it in 64 MB parts straight to the store with URLs the API signs, each for
  its exact size; `pull` and HaryX web download the same way. The limit rose from 10 MB to 1 GB
  encrypted. Profiles stored before were dropped: push them again. Clients before this release can
  still push and pull profiles up to 10 MB through the old endpoint.
- **`haryx ai profile export` is about 2 to 5 times faster.** The export's working copy is no
  longer flushed to disk file by file (only the finished `.haryx-profile` is); a 465 MB export went
  from 65 to 29 seconds, one without history from 38 to 7.5.

### Added

- **Upload a profile from HaryX web.** Profiles has an "Upload a profile" panel: pick a file made
  with `haryx ai profile export`, name it, and it is encrypted in the tab with your sync key and
  uploaded in parts. Up to 3 profiles, 1 GB each.

### Fixed

- **A file too large for GitHub no longer stops Second Brain from syncing.** A file over GitHub's
  100 MB limit that is not stored in Git LFS (or over LFS's 2 GB), or one git cannot read, is left
  out of the commit and stays on this machine; everything else keeps syncing. Before, the push
  failed on every sync until the commit was undone. `haryx brain status` lists the files left out
  and why (`skippedFiles` in `--json`), and so does the Second Brain page on macOS and Windows, with
  Show in Finder / Show folder.
- **Second Brain says at once when a file is left out or storage is full.** Both apps notify once
  per file left out (one notice for more than three), and notify "Git LFS storage is full" or
  "GitHub refused a file over 100 MB" on the first failed sync instead of after three. A push
  GitHub refuses for a large file now reads as `error.kind = too-large`, not `other`.
- **Notion files that could not be copied are reported.** A Notion attachment over 100 MB or one
  whose download failed used to keep Notion's link silently, and that link expires within the
  hour. It is now listed under `connections.notion.skippedFiles` and notified like other skipped
  files.
- **Clicking a collapsible's label opens it, not only its chevron.** On macOS, Second Brain's
  pull-only file list, its sync error "Details", and "Use another GitHub account" now toggle from
  the whole label row, like every other collapsible. The Windows app and HaryX web already did.

## [0.5.2] - 2026-12-15

### Added

- **A notification when a HaryX update comes out.** After the hourly check, both apps post "HaryX X
  is available" (Notify me) or, once Install automatically has downloaded it, "HaryX X is ready to
  install"; the menu bar panel and tray flyout already offer Install and Restart. Each version is
  announced once per run, and Only when I check stays silent. A new switch in the notification
  settings, "A HaryX update is available or ready to install", turns it off, and it syncs between
  machines as `notifications.update`. On macOS, clicking it opens About & Updates.
- **HaryX web has an Overview page.** It opens on the account you used last (its 5-hour and week
  readings, at display size), beside a chart of every account's week: the account used last in
  cyan, anything at 85% or more in amber or red, each named at its line's end with its own dash.
  Below it, "Needs attention" lists up to four accounts at 85% or more or with a stale reading.
- **A light, dark or system theme switch in HaryX web**, next to the logo; the choice is kept in
  your browser.

### Changed

- **HaryX web is redesigned.** A sidebar with the HaryX mark, the sections, Jump to (⌘K) and the
  account used last replaces the top bar; pages sit in rounded panels; the active section is marked
  by a stretch of the tide line, and on Overview the line under the title is your last-used
  account's real week. Pages and panels ease in, figures count up and chart lines draw in, all
  skipped under Reduce motion. Team shows a mismatched key as one tag and one banner with what to
  do, and says why Approve is unavailable.
- **The website is redesigned.** The hero carries the install command and a view of HaryX web;
  features read as short lines with a drawing and one command each; new sections show HaryX web's
  pages, the mascots and what each mood means, where each app lives, and common questions. Docs
  pages use lighter tables and code blocks and a narrower text column.
- **HaryX web and the website are set in Albula Pro** (licensed), the HARYX title included; code
  stays in Geist Mono. Apps and CLI: no change, as these are the two websites only.

### Fixed

- **HaryX web's Profiles page no longer loads forever** when the sync key is missing; it asks you to
  unlock instead.

- **A new release reaches the apps within the hour.** Both apps checked once a day, and that check
  read an answer the `haryx` CLI had kept for up to a day, so a release could take up to two days to
  show up. The apps now ask the HaryX API every hour, and the CLI keeps its answer for an hour
  instead of a day (`updates.check` hints and `haryx upgrade --check` see a release within the
  hour). The HaryX API already refreshes from GitHub every 10 minutes.

## [0.5.1] - 2026-12-15

### Changed

- **The macOS dashboard opens about 30% faster** (1.0 s to 0.75 s after launch settles, 0.83 s to
  0.54 s on reopen, with about 20% less app CPU). The window takes its saved size before SwiftUI lays
  out the account cards, rather than first at a default size, and the terminal icons in each
  card's "Run in" menu are looked up once per open dashboard. macOS only: both changes are to the
  AppKit window and SwiftUI views, which the Windows app (Tauri) does not have.
- **Opening the AI pages costs less CPU.** The Gemini, Antigravity and Codex doctors remember each
  tool's version until its executable changes (another path, modification time or size, or after a
  day), so they stop starting Gemini CLI's Node on every page open: about 0.9 s of CPU each time.
  `haryx ai wake status` lists the accounts without reading each one's credentials from the
  Keychain (0.3 s of CPU and 0.8 s of waiting per call before). Both apps get this through the CLI;
  neither app changes.

### Fixed

- Codex: the background job that restarts Codex's background server after a switch now finds a
  `codex` installed by Homebrew or in `~/.local/bin`. It ran with launchd's bare PATH and reported
  "no `codex` on PATH", so new sessions stayed on the previous account.

## [0.5.0] - 2026-12-15

### Added

- Install global skills from a repository in Setup profiles on macOS and Windows or with
  `haryx ai profile agents`. Copy the install command, update or remove a recorded skill, or
  compare a hand-installed copy before adopting it. HaryX backs up copies before update and adoption.

- **Second brain: choose the GitHub sign-in and the repository** when setting up a new machine.
  `haryx brain auth --list` shows each GitHub sign-in this machine has (WeCoAp link, gh, kept
  token) with the account it signs in as; `haryx brain auth --use <wecoap|gh|token|auto>` makes git
  use only that one here (kept per machine, never synced; `auto` is the old first-that-works order).
  Linking WeCoAp or pasting a token now also chooses it. `haryx brain repos` lists the private
  repositories the chosen sign-in reaches. In the macOS and Windows apps, the setup page's sign-in
  step becomes a picker when there is more than one, "Use another GitHub account" adds one, and the
  repository step offers "Your repositories" next to the field.
- **Second brain: Notion.** `haryx brain notion connect` keeps the whole vault and a
  Notion page (with everything under it) in step, both ways, on each sync, so you can write in
  Obsidian or Notion: pages as notes, child pages as folders, database rows as notes with their properties, files copied into
  `attachments/notion/`, renames, moves and deletions (to Notion's trash). A note edited on both
  sides is three-way merged; overlapping lines get markers in the vault and Notion keeps its text
  until they are fixed. Notes already on both sides come together on the first connect; the same
  name on both sides keeps both. `AGENTS.md`, `attachments/`, `drawings/` and drawings stay in
  the vault only. One machine runs the connection (`run-here` moves it). The token syncs end-to-end
  encrypted. The macOS and Windows apps gain a Connections section with Connect, Run on this
  machine and Disconnect (asks first: it stops Notion on every machine). `brain-status.json` gains
  `connections`; new setting `brain.notionMachine`.
- **Grok Build, GitHub Copilot CLI and Zed accounts** on the CLI, macOS and Windows:
  `haryx ai --provider grok|copilot|zed` with `add`, `list`, `switch`, `login`, `alias` and
  `remove`, and `add-key` for a Grok API key (from its prompt or stdin only). HaryX saves each
  account's sign-in and swaps the one the tool uses. Grok signs in with `grok login` and Copilot
  with `copilot login` in the terminal; for Zed, HaryX opens Zed and waits while you sign in
  there. Zed reads its sign-in only at start, so a switch needs Zed closed or `--reopen`; the
  apps ask "Quit Zed to switch?". Usage: Grok's credits for the month (or week), Copilot's
  premium requests for the month, nothing for Zed (HaryX never contacts Zed's servers).
  Auto-switch for Grok and Copilot (`auto on|off --threshold 50–100`, 95 by default, off until
  turned on, checked every 5 minutes in the background). Accounts sync end-to-end encrypted;
  `remove` forgets an account on this machine only. Copilot: `COPILOT_GITHUB_TOKEN`, `GH_TOKEN`
  and `GITHUB_TOKEN` win over the saved sign-in (`haryx ai doctor` warns), and `add` and `switch`
  refuse while Copilot keeps several signed-in users. Known limit: the same Grok account used on
  two machines at once can sign one of them out.
  - Windows: Copilot switches only the sign-in in its plaintext `config.json`; a sign-in kept in
    Credential Manager is not switched yet.
  - macOS only: Grok and Copilot rows in the desktop widget, because Windows 11 widgets need a
    packaged app.

### Changed

- Setup profiles on macOS and Windows now separates **This machine** from **Saved profiles**.
  See the saved profile count and compare a snapshot with your live setup before applying it.

### Fixed

- **Second brain: drawings.** An Excalidraw drawing changed on two machines no longer gets conflict
  markers that break it: both copies are kept, as for images (`*.excalidraw.md` and `*.excalidraw`
  are `merge=binary`, added to existing vaults on their next sync).
- **Sync: settings saved during a sync are kept.** A setting changed while HaryX sync talked to the
  server (such as the Notion runner saved by `brain notion connect`) was removed when the sync
  wrote back; sync now changes only the keys the merge changed, for settings and app preferences.
- Second brain: setting it up from the macOS app no longer shows the new vault's status as an
  error. `haryx brain init --json` printed the background-sync and AI-agent answers before the
  status, so the app could not read its reply; it now prints the status alone, as every other
  `--json` answer does. The setup itself always went through.
- Codex: switching accounts while Codex runs no longer loses the tokens Codex was just refreshing.
  HaryX now holds Codex's own `auth.lock` from reading the live sign-in to writing it, as Codex
  does, so a parked account no longer comes back signed out with `refresh_token_reused`.
- Codex: when Codex keeps a second sign-in beside the active one (`other_sessions`), HaryX's
  accounts no longer save a copy of it, and a switch keeps the live file's own. A switch used to
  put back that sign-in's old, already-rotated tokens.
- Codex: the active account's limits come only from sessions that account started. A session
  begun before a switch keeps its account and its limits, and used to show as the new account's.
  Limits Codex keeps for one model alone no longer stand in for the account's limits.
- Codex: an account signed in through another OpenAI sign-in server refreshes there, with the
  client Codex recorded, as Codex does. HaryX follows only an `https` address on an `openai.com`
  host, and refreshes anything else at `auth.openai.com`.
- Gemini: a switch now says when it does not reach a plain `gemini`. Gemini CLI reads the key
  HaryX writes in `~/.gemini/.env` only in folders it trusts, and a project's own `.env` in the
  current folder or above is read instead of it. Both are listed with the switch (and in
  `haryx ai --provider gemini doctor`), with `haryx ai --provider gemini run`, which works in any
  folder. Both apps show these lines under the switch, as they show its other warnings. HaryX
  still never writes your `~/.env`.
- Antigravity: an account no longer looks spent to auto-switch because of a quota bucket agy
  marks disabled, or a remaining share outside 0 to 100%. The quota check and the sign-in window
  no longer pick up an API key, Application Default Credentials or another server from your
  shell (`GEMINI_API_KEY`, `GOOGLE_API_KEY`, `AGY_ADC_AUTH`, `GOOGLE_GEMINI_BASE_URL`,
  `CLOUD_CODE_URL`), and the quota check no longer lets agy update itself. `haryx ai --provider
  antigravity run` keeps your shell as it is.

## [0.4.0] - 2026-12-14

### Added

- **Second brain**: an Obsidian vault in a private GitHub repository, synced both ways on every
  machine that runs HaryX (`haryx brain`). `haryx brain init <folder> --repo <owner/name>` sets
  it up in the folder you choose (never a default), turning a folder of notes into the repository
  or cloning into an empty one, with Git LFS for attachments. A background sync runs every two
  minutes (launchd on macOS, Task Scheduler on Windows). A note changed on two machines at once
  keeps Git's conflict markers on the machine that synced second, and that machine holds its
  pushes until the markers are gone; an attachment changed on both sides keeps both copies. git
  signs in through HaryX (the WeCoAp GitHub link, the `gh` login, or a pasted token that syncs
  end-to-end encrypted), never through the user's global credentials. The repository name syncs
  as `brain.repo`, so other machines offer the setup. `haryx brain agents on` links a
  `second-brain` skill into every installed AI agent; `haryx brain open` opens the vault in
  Obsidian. `haryx brain move <folder>` points this machine at another folder (an empty one, cloned
  into, or a copy of the vault; never a folder of other files), and `haryx brain disconnect` stops
  syncing here and keeps the notes. Linux only: no background installer; `haryx brain schedule on` prints a systemd timer
  and a crontab line instead, as for wake.
- **Second brain page** in both apps, last under **Set up**. Not set up: three steps in the
  order they are needed (GitHub sign-in, the repository with a Create on GitHub link, the folder,
  whose field starts empty), and Set up stays disabled, saying what is still missing; the offer to
  set up from `<repo>` when the repository arrived from another machine. Once set up, a reading at
  the top (state, last sync, when the next sync runs, what waits to send or receive) with **Open in
  Obsidian**, then Sync, Vault and AI agents sections; Vault offers **Change folder…** and
  **Disconnect this Mac/PC** (asks first, keeps the notes). Conflicted notes show how
  long pushes have been held and how to clear the markers; errors have a plain headline, git's
  own message under Details, and a fix. The menu bar panel and the tray flyout get a Second brain
  row (state, Open in Obsidian, Sync now). Notifications for a new conflict, three failed syncs in
  a row and a lost GitHub sign-in, with their own switch (synced as `notifications.brain`).
  Windows only: clicking a notification does not open the page, because Tauri's notification
  plugin has no click callback on desktop.

## [0.3.17] - 2026-12-11

### Fixed

- The macOS app uses far less CPU. With the menu bar panel open it sat near 40% of one core; it
  now stays under 3%. Each mascot frame made SwiftUI re-lay out the whole reading around it, so the
  mascot now animates in its own layer. The panel and the dashboard also stopped redrawing after
  closing (they kept their views alive and redrew on every session scan and usage refresh), which
  brought idle CPU from about 8% to about 3%. Moving between accounts in the
  dashboard costs about a third of the CPU it did: it no longer re-runs the details panel's open
  animation, and the panel's rows change in place instead of animating (the Advanced fold in the
  account details now opens without sliding, as under Reduce Motion). Mascot poses repeat every few frames, so cached
  frames are reused instead of redrawn. macOS only: the Windows app draws mascots on a canvas with
  no layout pass and already pauses polling and mascot timers in hidden windows; its pose function
  takes the same repeat so both apps keep the same poses.

## [0.3.16] - 2026-12-11

### Added

- Antigravity account names sync between machines. A name travels only between machines whose
  Antigravity profiles are signed in to the same Google account; the sign-in itself never syncs, and
  a name for an account this machine has not signed in to creates nothing. Older HaryX versions
  ignore these rows.
- Release mail, the one opt-in mail: a consent of its own, off until you allow it, that emails you
  when a new HaryX version is released. Each mail carries a one-click unsubscribe link
  (`List-Unsubscribe` and `List-Unsubscribe-Post`), which withdraws the consent with source `mail`.
  Withdrawing it erases nothing, so it asks no erase confirmation.
  - CLI: `haryx account consent grant|withdraw mail_releases`; `account consents` and `whoami`
    show it as "Release mail".
  - macOS and Windows apps: an "Email me about new HaryX versions" switch in the HaryX Account
    pane's Privacy section, asked through the consent sheet. It stays disabled with an older
    bundled CLI that does not list the purpose.
  - Web platform: a Release mail row in the Privacy center.
  - HaryX API: purpose `mail_releases`, and `GET`/`POST /api/v1/mail/unsubscribe?t=` (no sign-in;
    the same answer for every token). The consents endpoints list it only when the client asks
    with `?with=mail_releases`, so older CLIs, which would refuse an unknown purpose, keep working.
- More account mail from the HaryX API:
  - A receipt when you withdraw a consent, or when a sync reset deletes your synced data.
  - A notice on the first upload of sync data from each new sign-in, so a machine you do not
    recognise shows up in your inbox. Your first machine to sync gets none.
  - A notice when HaryX's privacy policy changes, once per version, to each user whose consents
    were given under an older one. Off until the server sets `HARYX_POLICY_VERSION`.
  - Migration `0009_account_mail.sql`; `HARYX_API_URL` sets the API's public URL for the
    unsubscribe link (default `https://haryx.wecoap.com/api/v1/`).
- The web Team page lists the team's shared accounts: an admin sees every one and who holds it, a
  member the ones they hold. Names show once you unlock sync and hide when it locks; the remove and
  leave dialogs name the accounts that go. To make this possible without a token reaching the
  browser, admin clients now write a label per share (email, org, alias, kind, sharer; no token),
  end-to-end encrypted to the team key, and seal labels again after a key rotation. Shares made with
  an older HaryX get their label on the admin's next sync. API: `GET` and `PUT
  /teams/{team}/share-labels`. `haryx team show` now lists a member's shares too.
  macOS: the note under Shared accounts about Unshare and Rotate shows only to admins; Windows: no
  change (it already hid it).
- Setup profiles, both apps: an **On the server** section lists the saved profiles kept on the
  HaryX server (name, size, when uploaded), with **Get** (download it as a saved profile, asking
  first when one of that name exists here; nothing is applied) and **Remove**. The selected saved
  profile gets **Upload to sync** (macOS: next to Diff; Windows: in its More menu). The section shows
  how many of the 3 the server keeps, and Upload is disabled with the reason when it is full. Signed
  out or with sync locked, the section says how to fix it and offers no actions. They run the
  existing `haryx sync profile push|pull|remove|list`; CLI: no change. Web: no change (it already
  lists them with Download).

## [0.3.15] - 2026-12-10

### Added

- `haryx ai profile agents --json` gives each skill copy its size and the date of its newest file
  (`bytes`, `modified`). Both apps show them in the side panel as "Changed", and when a row's copies
  differ they mark the newest, so "Replace Codex's copy" is a choice you can judge.

### Changed

- Settings pages (App preferences, Team, Wake, Folder mappings and the rest) fill the dashboard
  window's width on macOS and Windows, instead of a 680-wide column that left an empty band on the
  right of a wide window. `DESIGN.md` "Settings Row" says so.

### Fixed

- macOS menu bar panel: side-by-side buttons (Run and Manage on a provider, Switch and Terminal on
  Claude) no longer melt into one glass shape. The Windows tray flyout has no glass and was not
  affected.
- Auto-switch with Live usage on could leave an account that had run out in use for up to about
  five minutes, with its sessions stopped at the limit. Each live reading kept HaryX off the usage
  endpoint for five minutes, and a session refused at its limit sends no new reading. Near the
  switch line, HaryX now asks the endpoint after one minute with no new reading. The CLI changes;
  both apps word the Live usage setting to match.
- Setup profiles: the This machine table on macOS could not be scrolled, so only the first 12
  skills, MCP servers or plugins showed. It now scrolls in its own box of 12 whole rows with its
  scroll bar shown, the Skills · MCP servers · Plugins switch gives each count, each agent's column
  heading shows the chevron of its share menu, and a different copy is marked in amber. The saved
  profile's categories are hairline rows again instead of sections spaced apart.
- Setup profiles, both apps: a search no longer follows you to another kind of item, where it hid
  every row; an empty search result names what was searched and offers Clear Search. The CLI is
  unchanged.
- Setup profiles, both apps: an agent column's share menu on macOS offered skills and MCP servers
  together, and appeared on Plugins, which cannot be shared; it now copies only the kind on show,
  as on Windows, and both apps name it ("Copy the skills Codex lacks…"). A key under the table
  explains each mark, and the arrow keys move the selection and its side panel (Escape closes it).
  macOS has one Refresh, in the toolbar, which now reads the agents as well as the saved profiles.

- Setup profiles, both apps: the This machine search ignores accents as well as case: a query typed
  with a Vietnamese keyboard ("có", "ước") no longer empties the table.
- Setup profiles, both apps: the side panel lists the agents that lack an item once ("Does not have
  it: Codex, Gemini CLI, …") with one Add to… menu, instead of a block per agent.
- Setup profiles, macOS: a clicked table no longer keeps a blue ring around its box; the selected
  row shows the focus as in a native list. The agent column headings no longer break mid-word
  ("Antigrav-ity"). Windows never had either problem.

## [0.3.14] - 2026-12-09

### Added

- Share skills and MCP servers between coding agents, and carry every agent's setup in a profile
  (plan: `docs/agent-share-plan.md`).
  - CLI: `haryx ai profile agents share --to AGENT [--from AGENT] [--kind skill|mcp] [--name NAME]...
    [--replace] [--dry-run] [--yes] [--json]`.
    - A skill is linked to its one real folder (a junction on Windows, no privilege needed); where no
      link can be made, it is copied.
    - An MCP server is written in the target agent's own format: Codex's `config.toml` is edited in
      place, so its comments stay. A JSON file with comments is left alone, and the plan shows the
      block to paste by hand instead.
    - Secret values are copied as they are, and the plan names each server that holds one.
    - One backup per run; `haryx ai profile rollback <id>` undoes it. JSON: `agent-share-plan.json`.
  - Profiles: new category `other-agents`, on by default. It carries the skills and MCP servers of
    Codex, Gemini CLI, Antigravity, OpenCode, Copilot, Cursor, Windsurf and `~/.agents/skills`, so
    `ai profile apply`, `export`/`import` and `sync profile push/pull` move them between machines.
    `agents --against NAME` compares every agent the profile carries, one line per agent. Older
    haryx ignore the category and apply the rest.
  - macOS and Windows: Add to / Replace in the side panel, "Copy what <agent> lacks" in each
    column heading, a preview with secrets flagged and replacements unticked, and Undo.
  - Fixed on the way: rolling back an apply now removes a folder the apply created, not only its
    files.

- See what every coding agent on this machine can use (plan: `docs/agent-inventory-plan.md`).
  - CLI: `haryx ai profile agents [--kind skill|mcp|plugin] [--gaps] [--agent ID] [--against NAME]
    [--json]` reads, and never writes, the skills, MCP servers and plugins of Claude Code, Codex,
    Gemini CLI, Antigravity, OpenCode, GitHub Copilot (CLI and VS Code), Cursor and Windsurf,
    whichever are installed. It counts every folder an agent reads, in its order (Codex, Gemini CLI,
    OpenCode, Copilot, Cursor and Windsurf also read `~/.agents/skills`; Antigravity does not), marks
    different copies of the same skill or server, and names the copies an agent does not use. MCP
    servers show their program or host and the names of their variables, never the values.
    `--against NAME` compares with a saved profile (Claude Code's part, as that is what a profile
    holds). JSON: `agent-inventory.json`.
  - macOS and Windows apps: Setup profiles opens with a **This machine** table: one column per
    agent, filters for skills, MCP servers and plugins, "Only gaps", search, Compare with a saved
    profile, and a side panel with where each copy comes from. The page no longer says "For Claude".
  - Checked against Codex, Gemini CLI 0.72.0, Antigravity CLI 1.5.25, OpenCode 1.18.7 and Cursor's
    `cursor-agent` on macOS. Windsurf and the Windows paths are from the vendors' docs and tests
    only, not yet seen on a real install.

## [0.3.13] - 2026-12-09

### Added

- One AI dashboard for every provider (plan: `docs/unified-ai-dashboard-plan.md`).
  - CLI: `haryx ai accounts [--only claude,gemini,antigravity,codex] [--json]` lists every
    provider's accounts in one shape, read in parallel: each account's common fields (`label`,
    `plan`, `active`, `signedIn`, usage `windows`…) plus its provider's own object in `extras`; a
    provider that can't be read keeps its place with an `error`. JSON: `accounts-all.json`.
  - macOS and Windows apps: the provider tabs are gone. Accounts, Usage, Sessions and Auto-switch
    each show every provider on one page, a section per provider, with a filter row (All, Claude,
    Gemini, Antigravity, Codex) shared by the first three. Every provider's accounts use the same
    card and the same side panel (Switch, Rename, Sign In Again, Remove, plus Codex's recent
    sessions and Continue a Session Here, Gemini's key or Vertex project, Antigravity's model
    windows). Each mascot carries its provider's logo at its bottom-right; Antigravity gets its own
    mark (an arch) so it reads apart from Gemini. Wake, Folder mappings and Setup profiles say "For
    Claude". Preferences › Providers hides a provider (synced as `providers.hidden`). The menu bar
    panel and the tray flyout list one row per provider; the open one shows its full reading.
    Codex's Auto-switch section gains its threshold and "API keys as overflow". On Accounts and Usage a
    provider's section folds from its header, remembered on this machine; a provider's header is
    the top level (larger, with a rule under it) and Claude's groups sit a level below it (a folder,
    smaller secondary text, their cards indented on a rail). Every provider's account mascot can be
    changed in its side panel (Advanced: species and colour), synced like Claude's.
  - Gemini, Antigravity and Codex now come from `haryx ai accounts`; Claude keeps `haryx list`.
    Antigravity's quota (a Google call per account) is read at launch, when a page or row showing
    it opens, on Refresh and after an action, never on the timer.
  - Upgrading: the saved provider tab becomes the panel's open row (Google becomes Antigravity
    when it has accounts, else Gemini). A custom `haryx` too old for `ai accounts` is retried with
    the app's bundled copy; without one, a notice on every AI page asks to update it, and both apps
    still show the other providers from their own commands.
  - Every account, Claude's included, leads with its tightest window (the one with the most used),
    labelled, on cards, the in-use card, the menu bar panel and the tray flyout; everything reads
    "% used". A folded provider's header keeps its error and says how many accounts are at or near
    their limit. A provider whose read fails shows its section with the error instead of
    disappearing; Claude's section always shows unless hidden. Every card has the "…" and
    right-click menu with its provider's actions. The tray flyout's open provider uses the same
    layout as the macOS panel (in use, then Others with Use / Sign In / Run), with "+" for every
    provider. Codex usage groups by session too. Account cards on macOS open from the keyboard and
    VoiceOver. Copy is the same on both apps ("Out of rotation", "AT LIMIT", "Run: most quota
    left").

- Codex CLI accounts: OpenAI's Codex CLI next to Claude Code, Gemini CLI and Antigravity CLI.
  - CLI, `haryx ai --provider codex`: ChatGPT sign-ins (`add`, a `codex login` in an empty staging
    home, so the current sign-in is never revoked; `--device` for a device code; `--again` to sign
    a signed-out account in again) and API keys (`add-key`), `import` of the sign-in Codex uses
    now, `switch` (swaps the live sign-in in `auth.json`, the `Codex Auth` keyring entry or the
    encrypted `secrets/codex_auth.age`, as Codex's `cli_auth_credentials_store` says; tokens Codex
    rotated are kept first; a live sign-in HaryX can't keep in an account, unreadable or of
    another kind, is first copied to `backup/auth-<time>.json` in the Codex store, owner-only, and
    the switch says where; `ephemeral` is refused), a warning when Codex is running, `repair`
    (also on every `list`) when a running session signs the old account back in, 5-hour and weekly
    limits (the active account from Codex's session logs, the others from the usage service,
    refreshing their tokens), auto-switch (off by default; `auto on`, API keys only with
    `--api-keys on`, `--threshold` 50–100), `run`, `sessions` (recent sessions, their account, limit reached),
    `handoff <session> <account>` (switch, then `codex resume`), `usage` history from the session
    logs with estimated OpenAI API cost, and `doctor`. JSON: `accounts-codex.json`,
    `usage-report-codex.json`.
  - macOS and Windows apps: a Codex tab with account cards and limits, Sign In with ChatGPT, Sign
    In with a Device Code, Add API Key, Save Current Sign-In, a banner offering Save as New Account
    for a sign-in HaryX doesn't know, Switch, Run, Rename, Remove, Sign In Again, the Auto-switch
    switch, Recent sessions with Continue on Another Account, and usage history; a Codex section in
    the menu bar panel and the tray flyout; alerts (80% / 95%, may run out early, reset, signed
    out) under the existing switches; a watcher on Codex's sign-in, so repair runs within seconds.
    The macOS widget shows the active Codex account when no Claude account is active.
  - Sync: Codex accounts, ChatGPT sign-ins included, sync end-to-end encrypted as
    `provider-credential` rows. Only one machine refreshes each ChatGPT sign-in (a lease in the
    row, no server change) and passes the new one on; a machine installs a newer sign-in for its
    active account once no `codex` runs there; signed-out state syncs. Known limit, in the user
    guide: two machines running Codex on the same account at once can get one signed out.
  - HaryX web: not applicable — the web shows no provider accounts, and Codex sync rows are
    end-to-end encrypted.
  - Not yet hand-tested with real ChatGPT accounts, or on Windows (`docs/roadmap.md`).
- macOS desktop widget, "Claude usage": the active account's 5-hour and weekly usage with reset
  times (small), or two accounts (medium), for the desktop and Notification Center. The app writes
  a usage snapshot to `~/Library/Application Support/HaryX/widget.json` after each reading; the
  sandboxed widget may read only that file. macOS only, because the Windows 11 Widgets board takes
  widgets only from packaged (MSIX) Windows App SDK apps and the Windows app is an unpackaged
  install; the CLI has no UI.

- "Claude needs you" notification: a session that starts waiting on you (a permission prompt, a
  question, a network request) raises one notice naming the account and folder, under the session
  notification switch. Read from the record Claude Code keeps per session; `haryx ai sessions
  --json` now carries its `waitingFor`. macOS and Windows.
- 5-hour run-out forecast: `haryx list --json` puts `expectedPct`, `aheadOfPace`,
  `projectedExhaustionAt` and `willLastToReset` on the 5-hour window too (quiet for its first half
  hour), so the "may run out early" notice and the account panel's "5-hour run-out" line cover it.
  CLI, macOS and Windows.
- "Used elsewhere" notification: an account whose 5-hour usage rises 10 points or more within one
  window while no Claude session on this computer runs on it (claude.ai, another computer, a
  teammate on a shared account), under the usage notification switch. macOS and Windows; the CLI
  has no notifications.

- Windows app, Profiles: Export can encrypt secrets with a passphrase (typed twice, 8+
  characters) and include accounts and logins, which only travel encrypted, with the "Logins
  rotate" warning, as the macOS Export sheet does. Before, Windows always redacted secrets and
  could not export logins.
- Windows app: an account card's right-click menu has Export…, which opens Backup & maintenance
  with that account ticked, as on macOS. macOS and the CLI are unchanged: they already had both.
- Quick install from the menu bar panel (macOS) and the tray flyout (Windows): when a new HaryX
  release is out, its row shows Install next to Details. Install downloads and checks the update,
  shows "Downloading…", then offers Restart, as the About & Updates pane does. The CLI is
  unchanged: `haryx upgrade` already installs. On macOS a development build (`swift run`), which
  cannot update itself, keeps Details only.

### Changed

- Team share: sharing a setup token no longer asks you to accept a risk first. The CLI drops the
  `terms_unconfirmed` error and its warning; `--accept-risk` is still accepted, hidden and ignored,
  so older scripts and apps keep working. The macOS share sheet and the Windows share dialog drop
  the confirm step and stop passing the flag. CLI, macOS and Windows.
- HaryX web, from a design critique:
  - Phones: the full hero shows on Accounts, and on Usage and Profiles while they wait on it
    (locked, Sync off, a failed load); other tabs get one line (dot, name, 5h % · week %). The
    tab bar fades at the edge with more tabs past it and keeps the current tab in view.
  - A locked, Sync-off or failed state is said once: the hero has the headline and its one action,
    the section one muted line that points to it. "Could not reach HaryX." is now "Couldn't load
    your settings."
  - Team: requests to join come first as their own list; the invite form opens from "Invite
    people" and picks expiry (1, 7, 14, 30 days) and uses (1, 5, 10, 25, 50) from menus; Rename,
    Leave and Delete team move into a "Manage team" menu; Revoke asks first.
  - Revoke, approve, decline, role changes, renames, Allow and Withdraw, and signing out a machine
    say they worked.
  - Readings older than a day are drawn in tertiary and marked "Stale"; a Week Tide with fewer than
    two readings says "Not enough readings yet"; empty Highest 5h and Highest week cells show "—".
  - The desktop hero's cyan dot is back in the left gutter, as DESIGN.md has it.
  - Accessibility: account rows and the hero name keep a short name and describe their figures,
    machines and read time; input and select borders reach 3:1; the start screen says "Checking
    your WeCoAp sign-in…" after a second.
  - Web only: the CLI has no UI, and the macOS and Windows apps have their own layouts for these
    screens. The Windows app already confirms Revoke; the macOS app revokes an invite at once
    (`TeamSections.swift`) and is left for its own change.

### Fixed

- Design critique, phase 1 (behaviour, accessibility, copy, parity):
  - An account at its limit (5-hour or week at 100%, or exhausted) never offers Switch as the
    lead action: macOS and Windows cards, inspectors and the menu bar panel / tray flyout's Use
    step back to a quiet button, with "At limit until 21:00" as the card note and inspector state.
    A reading past 100% keeps its number, explained by "at limit". CLI: no UI, not applicable.
  - The provider filter on Accounts closes the details of an account it hides, and Claude's
    toolbar tools (filter, New group, Switch) show only while Claude is shown, on macOS and
    Windows. The filter stays one setting for Accounts, Usage and Sessions, shown on each and
    saying so in its tooltip. CLI: no UI, not applicable.
  - Readings name their tier in words beside the label ("near limit", "at limit", "ahead of
    pace"), on macOS and Windows, so they read without colour. Windows: Windows high contrast
    (forced colours) keeps the Tide Staff track, fill and pace tick, the Week Tide, cards, pills,
    buttons and switches; amber and red text get darker light-mode text tokens (`#9A4A00`,
    `#A4262C`, 5:1 and up on a card) and tertiary text is raised to 4.5:1. macOS: amber and red
    text use the same deeper light-mode colours (`#9A4A00`, `#B3261E`), staffs keep system orange
    and red. CLI: no UI, not applicable.
  - Auto-switch decisions read in plain words: the CLI's `no switch: below-threshold (7d 38% <
    50%)` is now "Stayed: week 38%, switches at 50%" (the `--json` event is unchanged). macOS and
    Windows show the same words, fold each run of routine checks into "Checked 47 times since
    21:00, no switch needed (…)" under "Hide routine checks", show log times as hour and minute,
    and show what a blank "Weekly switch line" (the line above's value) or "Also watch model
    limits" (none) means instead of "default". The Windows flyout's last auto-switch line gains
    its time, as on macOS.
  - Dead ends: a Wake row that failed signed out (401) carries Sign In Again; a 5-hour run-out
    time that has passed reads "Ran out at 21:01" in secondary; "Usage fetched" older than three
    refreshes is marked with a warning. macOS and Windows; CLI: no UI, not applicable.
  - Copy: "Out of rotation" is the one name for an account auto-switch leaves out (Windows said
    "Not used by auto-switch"); Windows status notes and notifications say "Sign in again" to
    match its button (macOS keeps "Sign In Again"); the week section's empty line no longer says
    "verdict"; pills read in sentence case ("In use", "Plus", "Admin") on both apps; a team's
    Admin pill is no longer live cyan; your own row on Team no longer repeats your fingerprint; an
    unknown API price reads "Unknown price".
  - Windows Accounts: one titled action per card (Switch, Sign in again, Turn on) with Run,
    Share and Desktop as icon buttons with tooltips, as macOS; the bottom add row is gone (every
    add path is in the header's Add Account menu, New group is a header button); the Status and
    Group filters show past 6 accounts; the empty state matches macOS ("No accounts yet", one Sign
    in button), as does the flyout's.
  - Windows parity: the flyout header has macOS's More menu (Open dashboard, Next account, Most
    headroom, Next available, Quit) and a chevron beside Dashboard that opens a chosen section
    (macOS: hold the button); Preferences › Providers shows each provider's logo and macOS's
    footer copy; Launch at login and the tray mascot are switches; a `--font-mono` token replaces
    seven repeated monospace stacks.
  - macOS: the Codex header spinner could run for good. The CLI runner now stops reading when
    the CLI exits (a background process holding its pipes kept the read open), the feed read
    times out after 90 s, and a failed Codex read no longer re-triggers itself through the auth
    file watcher. Windows already stops a CLI call at 60 s.

- Design critique, phase 2 (settings pages in the Tide Table layout):
  - Every settings-style page (Auto-switch, Wake, Folder mappings, Setup profiles, AI settings,
    Backup & maintenance, HaryX account, Team, App preferences, About & updates) is one column
    aligned under the page title, at most 680 wide, instead of a narrow form centred in a wide
    window. Each setting is a row: its name and a one-line description on the left, its control on
    the right, a 1px hairline between rows, section headings in SF Pro / Segoe semibold (DESIGN.md
    "Settings Row"). macOS: a `.tide` form style replaces the grouped Form's inset cards; controls
    stay native (Toggle as a switch, Picker, Stepper). Windows: every on/off setting is the app's
    switch (no native checkboxes), selects are a flat fill with a chevron and a small radius, at
    most one primary button per page, and destructive actions (Delete account, Purge, Unmap,
    Remove, Revoke, Unshare, Leave team, Delete team) are red text set apart from neutral ones;
    macOS does the same with a red destructive button style. CLI: no UI, not applicable.
  - Auto-switch: Claude, Codex and Antigravity share one rule block on both apps (DESIGN.md
    "Auto-switch Rule"): an "Auto-switch" switch, "Switch away at" with a stepper and "%" and the
    range the CLI takes (Claude 50–99.9%, Codex 50–100% in steps of 5; Codex said "Switch at"
    and used a text field on Windows), and a Tide Staff preview of the account in use with a
    "switches here" line at the threshold. Less-used options sit behind "Advanced", closed by
    default and remembered per provider: Claude's weekly switch line, headroom margin, check
    interval, wait between switches, failed checks before quarantine, API-key accounts, model
    limits and dry run; Codex's API-key accounts. Every option and its `autoswitch.*` config key
    is kept. Wake's "Skip at weekly use" gets a stepper and the same preview with a "skips here"
    line. CLI: no UI; its keys and ranges are unchanged.
  - Team: Leave team and Delete team are red, set apart from Rename, and confirm first, on macOS
    and Windows; macOS Revoke on an invite now asks first, as Windows and the web already did.
    CLI: `haryx team` commands are unchanged, not applicable.
  - Install and Sign In windows: the HaryX lockup at the top, the current step over a thin cyan
    staff (indeterminate while it runs, red when it fails), and the output behind "Show details"
    until there is some, opening by itself on a failure. Windows: both windows (they open
    520×520 now); macOS: its sign-in/install window gets the same lockup, staff and "Show
    details" fold (it already folded its output as "Terminal output"). CLI: no UI, not applicable.
  - A week with fewer than two readings says "Not enough readings yet" in tertiary text instead
    of an empty staff with a diagonal line, on Windows cards and Usage rows and on macOS cards,
    Usage rows and the menu bar panel. CLI: no UI, not applicable.
  - docs/user-guide.md and docs/roadmap.md describe the one dashboard with its provider filter
    (no per-provider tabs) and the settings layout above; DESIGN.md records the Settings Row,
    the Auto-switch Rule and the Threshold Preview.

- Windows: the "may run out early" notice gave its time in UTC; it now uses local time, as macOS.
- Codex: an account added while Codex had no sign-in stayed in HaryX only, so `codex` in a
  terminal still asked you to log in. `add` and `add-key` now make it the account Codex uses when
  Codex is signed out, and signing the active account in again installs its new tokens. An
  existing sign-in is still never replaced without `switch`. CLI; the macOS and Windows apps run
  the same command.
- Codex 0.174+: after a switch, new `codex` sessions in a terminal kept the previous account,
  because Codex's shared background server (`codex app-server` started for terminal sessions)
  reads the sign-in only when it starts.
  - CLI: after `switch`, an `add` that becomes live, an auto-switch and every `list`, HaryX
    restarts that server when no Codex session runs on it. If one does, `switch` says so, the
    restart waits until those sessions end, and `restart-server` does it now. `switch --json` adds
    `helper` (`restarted`, `waiting`, `failed`) and `helperSessions`. Sessions HaryX starts (`run`,
    `handoff`) use `codex --no-daemon`, so they always start on the live account.
  - Codex auto-switch also runs from the background agent (`haryx ai wake`), every 5 minutes, so
    it works with HaryX closed; `auto on` installs the agent when it isn't.
  - macOS and Windows apps: a switch whose restart is held back asks "Restart Codex's background
    server now?" (Restart Now stops the running sessions; Later lets HaryX restart it once they
    end). The auto-switch tooltip says it runs with HaryX closed.
- Website (haryx.wecoap.com) and its docs. Website only: the CLI and the macOS and Windows apps
  are not applicable, nothing in them changed.
  - Codex is no longer shown as shipped in 0.3.12: the roadmap lists it, with the one page per
    area and provider filter, under Next ("in the next release"); the feature line, the meta
    description, the trust note and the guide's Codex section say it is coming.
    `apps/landing/src/lib/providers.ts` holds one `CODEX_RELEASED` switch to flip at release.
  - The hero lede names Claude, Gemini and Antigravity (Codex coming) instead of Claude alone, and
    leaves "tide" to the section that defines it. The AI section line, the Web platform line (only
    Claude's synced readings) and the install notes ("Claude accounts need Claude Code") match
    what ships; the guide describes the provider filter instead of Google and Codex tabs.
  - "What it does" is three groups (Claude Code accounts, Other AI CLIs, Across machines and
    teams); auto-switch joined the switching line. The roadmap's Shipped list folds into one
    summary row with a "Full list" disclosure, so Next and Later stay in view.
  - The hero's lede and install command paint on the first frame; only the mark and the tide
    line draw in.
  - Docs: the user guide has a sticky "On this page" list at wide widths; prose lines hold to
    about 64 characters and list items wrap without one-word last lines; words no longer run into
    a following link or code ("forGemini CLI": the HTML compressor dropped line breaks, now off).
    The header's "Sign in →" reads "HaryX web →"; the footer's "© 2026." lost its full stop.

### Removed

- Code signing is out of the release pipeline: HaryX has no Apple Developer ID or Windows
  code-signing certificate. The release no longer imports a certificate or notarizes, and
  `package-dmg.sh` always ad-hoc signs, so the DMG still opens after allowing it once in Privacy &
  Security. The Windows installer was already unsigned and stays so. The docs and the landing
  roadmap no longer promise signed apps. The CLI is unchanged: its binaries were never signed.
- The notes on AI providers' terms of use (Anthropic's Consumer Terms and Usage Policy, Google's
  Gemini and Antigravity terms) are gone from the README, the CLI README, the user guide, the
  landing page and its guide, and code comments. The behavior facts stay: HaryX sends no model
  requests, auto-switch is off until you start it, and it never reads a Google sign-in. No app or
  CLI behavior changes with this.

### Security

- macOS: a HaryX secret too long for one `security -i` line (over about 2 KB: a Claude sign-in
  carrying MCP tokens, a Codex sign-in) is no longer passed to `security` on the command line,
  where `ps` shows it. HaryX's own Keychain items (`haryx`, `haryx-*`) now store such a value as
  several items written through stdin and read back whole. An older `haryx` reading one of them
  finds no usable credential. The items Claude Code, Codex and claude-swap read stay one item and
  are written as Claude Code writes its own. Nothing is written in-process through
  Security.framework: that gave items the partition of the ad-hoc signed `haryx`, and every later
  read, Claude Code's included, asked for the login keychain password. CLI only; the macOS app
  uses the CLI, and the Windows app keeps secrets in DPAPI files, not a Keychain.

## [0.3.12] - 2026-12-05

### Added

- Antigravity CLI accounts: `haryx ai --provider antigravity` (`add`, `login`, `run`, `list`,
  `usage`, `alias`, `remove`, `doctor`, `install`) keeps several personal Google sign-ins side by
  side, each in its own agy profile (`~/.gemini/haryx-agy-<n>/`), and shows each account's email
  and quota left. Both apps gain an Antigravity choice next to Claude and Gemini. HaryX never opens
  the Google sign-in: it launches the unmodified `agy`. Relies on two undocumented agy options
  (tested with agy 1.5.23). Not synced between machines yet; Windows not hand-tested yet.
- The menu bar panel (macOS) and the tray flyout (Windows) gain Claude / Gemini / Antigravity tabs,
  one choice shared with the dashboard. Gemini and Antigravity show each account with Run (and Make
  Default, or Sign In), Antigravity's tightest quota window with its reset, and a link to the
  dashboard; auto-switch, adding accounts and the switch footer stay on the Claude tab. The
  dashboard's provider picker became three tabs, so "Antigravity" no longer clips in the sidebar.
- Antigravity auto-switch: `haryx ai --provider antigravity auto on`, or the Auto-switch switch on
  the Antigravity tab of the panel, flyout and dashboard. A `run` without an account then starts as
  the signed-in account with the most quota left (`usage --json` names it as `next`). It picks at
  launch: a running session keeps its account, and a plain `agy` keeps Google's own login.
- The provider tabs show each tool's mark (Claude's starburst, Gemini's sparkle, Antigravity's
  arch), in the dashboard sidebar and in the panel and flyout tabs.
- Gemini and Antigravity look like Claude's accounts: in the panel and flyout, the lead account
  (Gemini's default, or Antigravity's account with the most quota left, with its quota as a large
  figure, bar and reset) above an "Others" table and a Run button; in the dashboard, a wide card for
  the lead account and a card grid with mascots for the rest.
- `haryx ai --provider gemini install` installs or updates Gemini CLI: `npm install -g
  @google/gemini-cli@latest`, or `brew install gemini-cli` on a Mac without Node.js. The Gemini tab
  of both apps has an **Install Gemini CLI** button.
- **Install Claude Code**, **Install Gemini CLI** and **Install Antigravity CLI** in both apps run
  the installer in HaryX's own install window instead of opening a terminal: live output, a field
  to answer the installer, Cancel, and the result. When it succeeds the app checks the tool again,
  so its banner clears without Check Again.
- Antigravity **Add Account**, **Sign In** and **Sign In Again** in both apps sign in through
  HaryX's sign-in window instead of a terminal: it picks Google sign-in, shows the Google link, has
  a field for the authorization code the Google page shows, and closes agy once the sign-in is
  saved. The CLI's `haryx ai --provider antigravity login N --until-signed-in` does the same; if
  that run is cancelled, the account keeps its earlier sign-in.
- The apps put their bundled `haryx` first on PATH, and say when a terminal runs another one.
  - macOS: Install (first launch, or Preferences › Terminal command) links the command into
    `~/.local/bin` and, when a new terminal would run another `haryx` (an older Homebrew one, say) or
    none, adds a marked block to `~/.zshrc`, `~/.bash_profile` or fish's `conf.d/haryx.fish` that
    puts that folder first. No password; the other `haryx` stays installed. Remove takes the link
    and the block away. The `/usr/local/bin` install (admin prompt) is gone, because Homebrew's
    folder comes before it on PATH; an existing link there is still recognised and removable.
  - Windows: Preferences › Command line shows which `haryx` a new terminal runs, and Add to PATH
    (or Put HaryX's first) puts the app's `bin` folder at the front of the user PATH.
- Gemini CLI accounts: HaryX keeps Google Gemini CLI API keys and Vertex AI projects next to your
  Claude accounts (`haryx ai --provider gemini`: `add-key`, `add-vertex`, `list`, `switch`, `run`,
  `alias`, `remove`, `usage`, `doctor`). `switch` sets the account a plain `gemini` uses, keeping
  your own lines in `~/.gemini/.env`; `run` starts Gemini CLI as an account in its own folder (Gemini
  CLI 0.25 or newer). Usage shows tokens and an estimated cost at Google's published API prices. Sync
  carries the accounts between your machines, end to end encrypted. The macOS and Windows dashboards
  gain a Claude / Gemini switch for the Accounts and Usage panes; the menu bar and the tray stay
  Claude only. Personal Google sign-ins moved to Antigravity CLI in June 2026; see the next entry. The HaryX API accepts two new sync row kinds (`provider-account`,
  `provider-credential`); older HaryX versions ignore them.

### Changed

- One **Google** tab replaces the separate Gemini and Antigravity tabs, in the dashboard and in the
  menu bar panel (macOS) and tray flyout (Windows). It lists Google sign-ins, which run in
  Antigravity CLI, and API keys and Vertex AI projects, which still run in Gemini CLI. A saved pick
  of Gemini or Antigravity opens Google.
- Antigravity's **Auto-switch** is now **Run picks most quota**, in both apps and in the CLI's
  `haryx ai --provider antigravity auto` messages: agy has no active account, so nothing is
  switched; a run with no account starts as the signed-in one with the most quota left. The
  command and the `autoSwitch` JSON key are unchanged.
- Google sign-ins are equal cards, with none drawn as the lead, since agy has no active account.
  In the menu bar panel and the tray flyout each sign-in is a card with its least quota left and
  reset time; click it for its quota by model and Run… or Sign In. On the dashboard every sign-in
  is a same-size card, and clicking a card's quota shows every model's window. "Next run" still
  marks the account a run without one starts as. The CLI has no cards; nothing changes there.
- The menu bar panel (macOS) and the tray flyout (Windows) lead with the tighter limit: once the
  week is tighter than the 5-hour window, the big figure is the week ("of weekly limit") and the
  5-hour window is the small line under it. Dashboard moved to the header beside refresh and add,
  and Terminal is an icon, so Switch shows the whole account name. A row's Use is neutral and
  shows on hover or focus; the first "Ungrouped" header is gone, the list's labels are easier to
  read, and the pace and week lines have more room.

## [0.3.11] - 2026-12-04

### Changed

- An account's usage read on another of your machines now names that machine ("Usage fetched
  2 min ago, on Home PC") instead of "on another machine", in the macOS and Windows apps
  (`list --json` gains `usageFetchedOn`). The name travels only in your own sync rows, never in a
  team's. Readings shared by an older HaryX still say "on another machine".
- Sign In Again is always the highlighted (amber) button wherever it shows, including for a login
  that is only close to expiring, on macOS and Windows.

### Fixed

- The web's Accounts page counted a setup-token or API-key account twice when the same email was
  signed in through the browser on another machine (12 accounts shown for 8). It now counts them
  as one, as the CLI and apps already do. Web only: the CLI and the macOS and Windows apps list
  this machine's accounts and already match by email.
- Usage: the Claude Code statusline bridge could store another account's usage for the active one.
  An idle session keeps showing the limits of the account it last ran on; after a switch (often
  auto-switch) the bridge credited them to the new account, and sync spread the wrong figure to
  your other machines (seen as 7d 5% for an account at 98%). A reading is now stored only when
  its reset times match the account's running windows, or, when no stored window can tell, when
  the session has answered since the switch (`sequence.json` records `switchedAt`).
- Usage: a statusline reading kept the id of the machine that took the reading before it, so it was
  shared as that machine's and that machine ignored it as its own.
- Windows: Sign In opened an empty sign-in window that could not be closed, and opening the
  dashboard from the tray could freeze the same way. Both windows were built on the app's main
  thread from a blocking command, which deadlocks on Windows. Windows only, because the macOS app
  opens its windows natively and the CLI has no windows.

## [0.3.10] - 2026-12-04

### Added

- The installers put the `haryx` command on PATH.
  - macOS: `install.sh` links the bundled CLI into `~/.local/bin` and adds that folder to PATH in
    the login shell's profile (`~/.zprofile`, `~/.bash_profile` or `~/.profile`) when it is missing.
    A `haryx` already on PATH is left alone; `HARYX_NO_PATH=1` skips the step. (The DMG has no
    installer step; the app's first-launch offer and the Homebrew cask's `binary` already cover it.)
  - Windows: the setup adds `%LOCALAPPDATA%\HaryX\bin` to the user PATH (no admin rights), and the
    uninstaller removes it; an update keeps it. Works for `install.ps1` and a downloaded setup alike.
- The doctor report in the apps: Maintenance (macOS) and Tools (Windows) open with a Doctor section
  showing what `haryx ai doctor` found (Claude Code's path, the signed-in email, the config read),
  Ready or each problem with its fix, and Run Doctor Again. Before, the apps showed the report only as
  a banner while something was wrong.
- `haryx ai doctor --fix` installs a missing Claude Code (Anthropic's installer) and reports again;
  it exits non-zero when Claude Code is still missing. With `--json` the installer's output goes to
  stderr, so the report stays parseable.
- `haryx ai doctor` checks Claude Desktop (`desktop` and `desktopDownload` in `--json`; a line in the
  text report on macOS and Windows). A missing Desktop is never a problem on its own: only Claude
  Desktop per account needs it. It looks where `haryx ai desktop open` does (on Windows the
  direct download, then the Microsoft Store package), so the two never disagree. The apps' Doctor
  section shows it, with Anthropic's download link.
- With Claude Desktop per account on and no Claude Desktop installed, AI Settings says so with the
  download link, and the cards' Desktop button offers the download page instead of an error (macOS
  and Windows).

### Changed

- `haryx --version` prints `haryx <version>` alone, without the `(claude-swap …)` suffix. The macOS
  app's Command line row in Preferences shows `haryx <version>` too, instead of repeating the name
  and the suffix. The Windows app doesn't show the CLI version.

### Fixed

- Windows: without Claude Code, Sign in and Add/Replace Setup Token failed with nothing to act on
  (Replace Token showed cmd's "'claude' is not recognized"). Sign in now checks first and offers
  Install Claude Code; the setup-token run says what is missing, with Install Claude Code and Try
  again. The setup-token run also finds `claude` where `haryx ai doctor` does (the installer's
  folder), not only on HaryX's own PATH, which misses a folder added after HaryX started. macOS
  offers the same install step when a sign-in or setup-token run finds no Claude Code.

## [0.3.9] - 2026-12-03

### Added

- Windows, experimental: Claude Desktop per account (AI settings › Claude Desktop, off by default).
  Account cards and their right-click menu get Set Up Desktop / Open Desktop / Show Desktop, which
  open Claude Desktop on that account's own folder, next to any other account's Desktop; HaryX
  never quits one on Windows (macOS still quits Desktop first, because macOS runs one copy of
  Claude.app). Each account's Desktop gets its own taskbar button with the account's mascot as
  icon, and a pinned button reopens Desktop as that account. Works with the Microsoft Store and the
  direct-download installs. Not yet proven that each folder keeps its own sign-in on Windows: an
  earlier test found one sign-in shared by all folders; this launches Desktop differently
  (as `GiovanniTrevisan/claude-multi-account` does) and needs the hardware checklist in
  `docs/desktop-windows-plan.md`.
- `haryx ai desktop open` works on Windows (side by side; `--relaunch` is ignored there), and
  `haryx ai desktop status --json` names each folder's running Desktop processes (`processIds`).

### Changed

- The user guide is now in English and up to date: `docs/user-guide.md`, and on the landing site at
  `/docs/guide/` (sidebar: Use › User guide). `/docs/huong-dan/` redirects there. It now covers Set
  Setup Token, `haryx ai desktop open`, the Live usage switch, Wake in the Windows account details,
  and the Windows app's own pane names. Docs only; the CLI and both apps are unchanged.
- The tray panel's (macOS: menu bar panel's) ＋ is a menu now, with the dashboard's three ways in:
  add the current login, sign in a new account, or add a setup token. The token choice opens the
  dashboard on Accounts with its token dialog, since that flow opens a browser and the panel closes
  when it loses focus.

### Fixed

- Windows: installing or updating HaryX while its bundled `haryx.exe` runs (Claude Code's statusline
  bridge, a "Claude as this account" terminal) no longer stops at "Can't write ...\bin\haryx.exe". The
  installer moves the running copies aside instead of overwriting them.
- Windows app: **Sign In New Account**, **Sign In Again** and **Add Setup Token** no longer hang
  at "Starting…". The app's terminal now answers the cursor-position query (`ESC[6n`) that
  Windows' pseudoconsole sends before it lets the run print anything (#20). macOS was not
  affected; the CLI has no embedded terminal.
- Cancelling or closing a sign-in or the Add Setup Token dialog now ends the whole run, including
  the `claude` it started, instead of only its direct parent (#21). Windows: each run is held in a
  job object that also ends it when HaryX exits or crashes. macOS: cancelling signals the run's
  process group. The CLI starts no background runs, so it is unchanged.
- Windows app: the account card's right-click menu works again. Every item that acts on the
  account (**Replace with setup token…**, **Switch to**, **Sign in again…**, the group items,
  **Copy email**) did nothing, because the menu closed before reading which account it was for.
  The macOS menu and the CLI were not affected.
- Windows app: the refresh buttons spin while they read, as on macOS: the dashboard's and the tray
  panel's while the accounts list is read, and Profiles, Usage and Unclaimed credentials while
  theirs load. A quick read still shows one whole turn; Reduce Motion pulses instead.
- Windows app: starting or stopping auto-switch shows at once in the Auto-Switch pane, the sidebar
  and the tray panel. Before, the window you clicked in could show the opposite of what was
  running, and the other window could miss the stop.

## [0.3.8] - 2026-12-03

### Added

- A user guide in Vietnamese: `docs/user-guide.vi.md`, and the same guide on the landing site at
  `/docs/huong-dan/` (sidebar: Use › Hướng dẫn). It covers install, the macOS and Windows apps,
  HaryX web, sync, profiles, teams, auto-switch, wake and troubleshooting. Docs only; the CLI and
  both apps are unchanged.

### Changed

- Landing site brought up to date with 0.3.7: Teams is listed under what HaryX does and moves to
  Shipped on the roadmap, with Homebrew/crates.io/PyPI/npm; Next is now signed apps and the first
  sync notice (Apple sign-in is live). The Windows and Web cards mention teams.

## [0.3.7] - 2026-12-03

### Added

- Teams: a team admin shares setup-token and API-key accounts with members
  (`docs/team-share-plan.md`). Shares are encrypted end to end to each member's sync key, so the
  HaryX API holds ciphertext only; browser logins are never shared. Members join by code/link or by
  email invite and are approved by an admin, who compares their key fingerprint. A shared account
  appears on every machine of the member as a read-only slot marked "Shared by <name> · <team>",
  and leaves them on the next sync when unshared or when the member is removed. Rotate sends a new
  token to everyone still holding the account. All members' machines share one usage poll schedule
  per shared account (team key), so a team does not multiply usage requests or 429s.
  - CLI: `haryx team list/show/create/invite/revoke/join/approve/remove/role/leave/rename/delete/
    share/unshare/rotate`; `list --json` accounts gain `shared`, `sync` reports gain `team`.
  - macOS and Windows apps: a Team pane (first under the HaryX heading), a Share action on token
    accounts, the shared badge, and Replace/Sign In disabled on shared slots.
  - Web platform: a Team page for members and invites, and a join landing at
    `/platform/join/<code>`. It never handles tokens.
  - HaryX API: migration `0006_teams.sql`, `/api/v1/teams…` and `/api/v1/me/recipient`; invite mail
    through the same SMTP settings as account mail (without them the admin sends the link).
  - Terms note: Anthropic's Consumer Terms treat a Pro/Max account as personal, and using one from
    another person's machine can get it suspended. Sharing a setup token asks the admin to accept
    that risk first (`--accept-risk` in the CLI).
- Account mail from the HaryX API, in Vietnamese or English (from your WeCoAp language): a welcome
  on your first sign-in, a notice when a new app or CLI signs in to your account, a receipt when a
  machine is signed out from HaryX web, and warnings 30 and 7 days before an unused account's data
  is erased. Mail goes only to a verified address. The API now keeps that address and your
  language, refreshed on each sign-in, erased with the rest of your data, and included in the data
  export. Server and web only: the CLI and both apps send the same requests as before, so they
  need no change.

### Fixed

- Windows app: the In use card's usage reading no longer spills out of the card when the details
  panel is open in a small window. The card now stacks by its own width, as macOS's does, not the
  window's, and the cards give way to the details panel instead of pushing it off-screen. Windows
  only: the macOS card already stacks when it doesn't fit, and the CLI has no UI.

## [0.3.6] - 2026-12-02

### Added

- `haryx ai desktop open ACCOUNT [--relaunch]`: open Claude Desktop as one account on its own data
  folder from the command line, as the macOS app's Set Up/Open Desktop button does. It creates the
  folder the first time (sign in there with that account), brings Desktop to the front when it is
  already on that folder, and with `--relaunch` quits a Desktop running on another folder normally
  before reopening it. macOS only, because Claude Desktop for Windows keeps its sign-in outside the
  folder, so a second folder opens already signed in as the first account
  (`docs/windows-app-plan.md`); the Windows app keeps no Desktop button for the same reason.
- Set Setup Token beside Sign In Again, on the cards and in the details panel, for an account that
  needs signing in, such as one synced from another machine that has no login on this one. It opens
  Replace with Setup Token, which keeps the account's alias, groups, priority and folder mappings.
  Both apps; on macOS's grid cards it is a key icon, for room.
- Windows app: a Wake section in the account details panel turns wake on or off for that account
  and shows its status, as macOS's does.
- Homebrew cask for the macOS app: `brew install --cask conghai20/tap/haryx` installs HaryX from the
  DMG and puts its `haryx` on the PATH. Homebrew 7 first needs `brew trust conghai20/tap`. macOS
  only, because the cask installs the macOS app; Windows has winget (waiting for the signing key).
- `haryx unclaimed --json`: the stashed credential entries as JSON (`id`, `slot`, `reason`), and
  `{"purged": ID}` with `--purge`. Both apps read it instead of the plain list, which stays as it
  was. macOS still reads the plain list when it runs cswap, which has no `--json`. On macOS, a list
  that can't be read now says so instead of showing "None stashed".

### Fixed

- Windows app: clicking an account card's name, mascot or usage opens its details panel. Only the
  card's bare edge did before, because the content covered the card's click target.
- Both apps run the `haryx` they ship with, ahead of one installed elsewhere. An older copy found
  first (a Homebrew `haryx` a release behind) has no `ai statusline`, which left Live usage stuck on
  "Checking…" and never turned on. Another copy is still used when its path is set in Preferences.
  The Live usage switch now says when it can't read its status, instead of "Checking…" for good.
- Releases update the Homebrew tap themselves (formula and cask), so `brew upgrade haryx` no longer
  stays a version behind when the manual copy is missed, as it did for 0.3.5.
- The DMG's `.sha256` names the file without the build folder, so `shasum -c` works after download.
- Changelog links for versions before 0.3.0, whose tags are gone, are removed.

## [0.3.5] - 2026-12-02

### Added

- Live usage from Claude Code, on by default in both apps (each turns it on once at launch;
  AI settings › Live usage turns it off, and off stays off). From the CLI alone:
  `haryx ai statusline install`. Claude Code reads usage from every reply and hands it to its statusline; HaryX's statusline
  stores it for the account the session runs on (the login of the session's config home), so that
  account is current within a reply instead of 3–5 minutes behind, and the usage endpoint is not
  polled for it while readings keep arriving. Your own statusline keeps showing (HaryX runs it with
  the same input) and comes back on `haryx ai statusline uninstall`. A reading is stored only when
  it moves usage forward, so an idle session's older figure never overwrites a newer one.
  Not yet checked against Claude Code on Windows, where it runs the command through Git Bash.
- The live-usage statusline names the session's account, its alias or else its email, before its
  use: `work · 5h 98% · 7d 79%`. A statusline of your own is shown as it is.

- Keyboard shortcuts in both apps' dashboards: ⌘1–⌘9 (Ctrl+1–9 on Windows) open the sidebar's
  first nine sections, Accounts to Backup; ⌘] (Ctrl+]) switches to the next account and ⇧⌘]
  (Ctrl+Shift+]) to the one with the most headroom; ⌘R (Ctrl+R or F5) refreshes. On macOS they sit
  in new Go and Account menus. The CLI has no dashboard, so nothing changes there.

### Changed

- Settings sit by what they belong to, the same in both apps. App preferences holds the app itself:
  launch at login, theme, the menu bar (tray on Windows: refresh interval, 5-hour %, mascot) and one
  Command line section with the `haryx` the app runs (version and path, shown once), the terminal
  command, Upgrade, data folder, log, and the CLI's own look and update settings. AI settings keeps
  what is about AI accounts (usage reading, notifications, usage history, terminal, run, Claude
  Desktop); its first section is now "Usage reading". About & updates no longer repeats the CLI.
  On macOS, ⌘, opens App preferences in the dashboard instead of a second settings window. The CLI's
  settings keep their keys; only where the apps show them moved.

- Clearer words in both apps. Wake's background check reads "On, checks every minute" with Turn
  On/Turn Off (was "Every minute" with Install/Remove) and says it runs while HaryX is closed; a
  wake skipped for an account held out of rotation says "Skipped: out of rotation" (was "account
  is off", which read wrong beside a wake toggle that was on); event times are relative with
  "1 Dec, 14:05" on hover instead of an all-number date. Auto-switch's launch setting says what
  happens with it off and on. Folder mappings says to choose an account before the folder, and that
  ~ is the home folder. The CLI prints the wake codes themselves, so it is unchanged.

- Sessions uses the dashboard's full width in both apps: it is a live list, not a form.

### Fixed

- macOS: a session's pid no longer shows a thousands separator ("pid 41,361").
- Windows: the Usage chart is drawn at its real width, so its labels stay the same size however
  wide the window is; the page title and banners line up with 720px form panes; Sign in again has
  readable dark text on the dark theme's amber and uses sentence case, like Turn on; "In use" keeps
  the cyan for its dot only; the update dot is grey, not warning amber; Sessions has its own icon
  instead of the terminal one; the flyout's out-of-quota row uses the theme's amber.
- Windows: the sidebar is one keyboard stop, moved through with the arrow keys, Home and End; its
  headings are real headings with valid ids, and the HaryX account menu in the sidebar footer opens
  on its first item and moves with the arrow keys.

## [0.3.4] - 2026-12-01

### Added

- Docs on the website, `https://haryx.wecoap.com/docs/`: install guides for macOS, Windows, Linux and
  the command line alone (Homebrew, npm, pip, uv, cargo, release archives), and a CLI reference
  generated from `haryx`'s own help. CI fails when the reference no longer matches the CLI.

### Fixed

- `pip install haryx` (and `pipx`, `uv tool install`) works on glibc Linux such as Ubuntu, Debian and
  Fedora. The Linux wheels were tagged `musllinux` only, so pip there found no wheel; the binary is
  static, and its wheel now carries the `manylinux2014` tag too.
- One email, one slot: `add-token --email X` (no `--slot`) for an email that is already a
  browser login replaces that login in its slot, keeping its alias, groups, priority, threshold,
  rotation state and folder mappings, instead of adding a second slot. The reverse holds too:
  `add` or `ai login` of an email held by a setup token replaces the token in its slot. Emails
  match in any letter case. An email signed in through several organizations asks for `--slot`.
  Both apps show the "Replaced the setup token…" line after a sign-in. Slots that are already
  duplicated stay as they are; remove the one you don't want.
- An account whose weekly (or other) window is at 100% no longer reads "usage unavailable" when
  its 5-hour window resets while polling waits out a refusal: a full window keeps the last reading
  trusted until that window resets (still within the 2-hour ceiling).

## [0.3.3] - 2026-12-01

### Added

- `haryx` is on npm as `@conghai20/haryx` (`npm i -g @conghai20/haryx`; the command is still
  `haryx`). npm refuses the plain name `haryx` as too close to `vary`. `haryx upgrade` and the
  Windows app's "haryx not found" hint use the scoped name.

## [0.3.2] - 2026-12-01

### Changed

- The update check (`haryx upgrade --check`, and both apps' About & Updates, which run it), the
  landing page and the install scripts (`install.sh`, `install.ps1`) look the latest release up at
  the HaryX API, `https://haryx.wecoap.com/api/v1/releases/latest`, instead of GitHub. The API asks
  GitHub and keeps the answer for 10 minutes, so clients no longer meet GitHub's rate limit; the
  files themselves still download from the GitHub release. `HARYX_API_URL` points the CLI and the
  install scripts at another API.

## [0.3.1] - 2026-12-01

### Added

- Both apps: the Add Setup Token form runs `claude setup-token` in a terminal inside the form, with
  its sign-in link (Open in Browser, Copy Link) and a field for the code the browser shows. The
  token it prints is shown in a box of its own with Copy Token, and replaces whatever is in the
  Token field. It is read from the run's raw output, so it is caught even when Claude Code clears
  its screen afterwards. After a code is sent the form says so; a code Claude Code rejects
  offers Retry, which starts a new sign-in in the same run. The Windows app gains the form itself (an "Add setup token…" button on the Accounts pane);
  until now only the CLI and the macOS app could add a setup token or API key.
- Both apps: "Replace with Setup Token…" on an account (its details panel, and the menu bar's account
  menu on macOS or the right-click menu on Windows) switches that account from its browser login to
  a `claude setup-token` token in the same slot. `haryx ai add-token --slot N` over the same email
  now keeps the account's alias, groups, priority, threshold, rotation state and folder mappings
  instead of starting it afresh, and when it is the account in use, makes the token the live login.
- A chip on each account card (macOS and Windows) says when the account signs in with a setup token
  or an API key; browser logins have none. `haryx ai list` shows the same as `· setup token` /
  `· API key`, and `list --json` gains `credential` (`setup_token` or `api_key`, absent for a browser
  login).
- The In use card (macOS and Windows) shows the account's groups as chips, or "Ungrouped", so you
  can tell which group automatic switching picks from first. Hidden while no account has a group.

### Fixed

- macOS: an account with no usage to show (such as "Usage unavailable") squeezed every name in the
  menu bar panel's list to one letter. Its reason now sits under its name, with "—" in the usage
  columns. Windows lists accounts as cards and was not affected.
- Both apps: a pasted sign-in code was typed into Claude Code but not submitted. Claude Code reads a
  long burst of input as a paste, and the Return sent with it was taken as part of the paste; the
  Return now follows the code on its own, a moment later. This affected the sign-in window too.
- Both apps: Claude Code's output in the sign-in window lost its spaces ("Pastecodehereifprompted")
  and repeated its spinner line, because its renderer places words and redraws with cursor moves
  that were dropped. The output is now replayed on a screen, as a terminal shows it.
- `add-token` stored anything it was given, so the sign-in code from the browser (`code#state`) was
  added as if it were a setup token and every usage read failed with HTTP 401. It now accepts only
  `sk-ant-…` tokens and names the browser code when it sees one; both apps show the same error under
  the Token field as you type.
- A setup-token account whose usage limit was reached showed "Usage unavailable" until the limit
  reset. Its last reading said "rejected, retry at the reset", and HaryX waited as told, but stopped
  trusting that reading after five minutes. The reading now stays in use until the window resets,
  as it already did when the usage endpoint returned HTTP 429. CLI fix; both apps get it through
  `haryx ai list`.
- Sync matches a setup token to an account by email. A setup token carries no organization, so
  the same account signed in through the browser on another machine (with its organization) was
  listed under "On your other machines" as if this machine lacked it, and that machine imported
  the token as a second account beside its login. Now the token is skipped there ("this machine
  has its own sign-in"), and neither machine lists the account. CLI fix; both apps get it through
  `haryx sync`.

## [0.3.0] - 2026-11-28

### Breaking changes

- HaryX accounts moved from Supabase to WeCoAp SSO (`sso.wecoap.com`) and the HaryX API
  (`haryx.wecoap.com`), both in Vietnam. Nothing migrates from 0.2.0's Supabase sign-in: a
  Supabase-era session is signed out and asks you to sign in again with your WeCoAp ID. `HARYX_SUPABASE_URL`
  and `HARYX_SUPABASE_KEY` are gone; `HARYX_SSO_ISSUER` and `HARYX_API_URL` point a build at a
  local stack. `haryx account delete` no longer deletes: it shows where to delete your WeCoAp ID.
  `haryx login --provider` is gone: sign-in always goes through the WeCoAp SSO page, which offers
  every method. Drop the flag from scripts.

### Added

- Sign in with WeCoAp SSO, the only way in: `haryx login` (`--no-browser` for the device grant) and
  one "Sign in with WeCoAp" button in both apps. The WeCoAp page offers GitHub, Google, Apple, and
  email and password.
- Consents, per Law 91/2025: Sync, and showing your machines on HaryX web, each asked before
  first use and withdrawable; withdrawing erases that purpose's data on the server. `haryx account
  consents`, `haryx account consent grant|withdraw sync|machines`, `haryx account export`,
  `haryx account machines`, `haryx account machine rename`. Both apps: consent sheets, a Privacy
  section (machine toggle, Withdraw, Export, policy link), and "Open HaryX on the web".
- Usage syncs end-to-end encrypted: one monthly summary per machine (tokens by day, account and
  model, plus 5h/7d readings; never a project path, session id or conversation text). The Usage
  pane says "It stays on this machine" only when it does not sync.
- HaryX web (`https://haryx.wecoap.com/platform/`): Machines (rename, sign out) and the Privacy
  center; Accounts, Usage and Profiles once you enter your sync passphrase in the browser, which
  the server never sees.
- "Signed out of HaryX from the web" in both apps when a machine is signed out remotely.
- HaryX web checks for a WeCoAp SSO session silently, in a hidden frame: a signed-in browser opens
  straight on the accounts, without a trip through the SSO page; anyone else gets the sign-in page.
  A check that gets no answer in 15 seconds offers Try again instead of waiting.
- The landing site links into HaryX web (Sign in in the header, a Web entry under "Four ways in",
  the footer) and its roadmap and feature list match this release: sync and HaryX web are shipped.

### Changed

- The landing site moved from `site/` to `apps/landing/`, where future landing pages will live.

- Set up panes, both apps. AI settings runs by task: usage (the CLI's usage readings now sit with
  the app's own usage settings), notifications, usage history, terminal, run, Claude Desktop, then
  one "Command line" section for display and updates. Choice settings read as words ("Auto",
  "Skip them") instead of raw values. Setup profiles explains what a profile is until one exists,
  labels its toolbar buttons, folds each category to a count and size (a category with a problem
  starts open), shows a repeated hook once with ×N, and offers Undo Last Apply only after an apply.
  Backup & maintenance folds the export accounts into one "Accounts" row ("All 20", "3 of 20")
  that opens to checkboxes, so a long account list no longer pushes Export down; it splits Import into accounts and
  usage, picks the usage hold time from a list instead of a 5-minute stepper, explains unclaimed
  credentials, and marks its purge buttons red. The CLI's version, executable, upgrade, data
  folder and log moved to About & updates. Windows keeps sentence-case buttons and has no Claude
  Desktop section, as before.

- Auto-switch `best` strategy: when candidates are within `hysteresis_pct` of the one with the most
  headroom, it now takes the one whose weekly window resets soonest, so quota that would reset
  unused is spent first. A clearly roomier account still wins. CLI only: both apps run `haryx auto`
  and pick up the change; their "Next in line" order stays a usage-% approximation.

- Menu bar panel (macOS) and tray flyout (Windows): an unstarted 5-hour window reads "starts on
  first use" instead of a bare dash, and the week line turns amber when the week is the tighter
  limit (over 50% and above the 5-hour). "Next in line" names each group once (switch order inside
  it), folds accounts held out of rotation into a "Held out (N)" line at the bottom, grows to 300 pt
  before it scrolls (macOS showed two accounts), names rows by alias or email local part cut in the
  middle, shows plan labels only when plans differ, and no longer dims an account at its limit. The
  footer Switch goes to the account with most headroom rather than repeating the first row's Use.
  Force Switch in the row menu is now "Switch Without Saving Current Login…" and asks first.
  Auto-switch in the header is a switch; Windows can now turn it on and off from the flyout. macOS:
  VoiceOver can open a row's account menu and Use it; the status lines share one mini glass button
  style; a Use that cannot be used is grey; the wake note says "wake skipped: not switchable".

### Fixed

- The landing site no longer fails to deploy after a release: Pages deploys only from `main`, and the
  release-tag run was refused by the github-pages environment. Publishing a release now starts the
  site build on `main`.

- macOS: in a narrow window the Usage pane was wider than the window, pushing the sidebar off its
  left edge. Each account's week now stacks (name and %, the tide, then pace and reset) when a row
  no longer fits, and the history controls wrap onto two lines, as the Windows app already did.
- macOS: purging one unclaimed credential now asks first, as on Windows.
- macOS: a collapsible list (profile categories, export accounts, an account's Advanced settings,
  the login's terminal output) opened only from its small chevron; a click anywhere on its row now
  opens or closes it, and its rows line up with the label instead of being indented. Windows export
  checkboxes now come before the account name, as on macOS.
- Both apps: "Also read Fable's weekly limit" sat above the setting it says it needs; it now
  follows "Read setup-token usage" and is off while that setting is off.
- Both apps: a hook whose command ends in a flag value (`--node /path/node`) was summarised as the
  flag's program ("node"); it now names the script the hook runs.

## [0.2.0] - 2026-11-27

### Added

- `haryx login`, `haryx logout` and `haryx whoami` (each with `--json`): sign this machine in to a
  HaryX account with GitHub or Google (`--provider google`), for sync between machines
  (coming). The browser opens and returns to a HaryX page that says who signed in, or why the
  sign-in did not finish; `--no-browser` prints the link instead. The session is kept in the
  Keychain on macOS and in a private sealed file elsewhere. Claude accounts are untouched: they are
  still signed in with `haryx ai login`, and `haryx login 3` now says so.
- `haryx sync`: sync between your machines, end-to-end encrypted with a sync passphrase (`sync unlock`;
  `sync passphrase` changes it). Carries `haryx config` settings (except `history.import`), the apps'
  preferences (`sync prefs get|set`), each Claude account's alias, group, priority, threshold and enabled state,
  and API-key and setup-token accounts. Claude browser logins never leave the machine: accounts that
  exist only elsewhere are listed by `sync status` to sign in here. `sync forget EMAIL`, `sync reset`.
- Usage share between machines (`usage.shareBetweenMachines`, on by default; acts while signed in
  to HaryX with sync unlocked): your machines spend one usage-endpoint budget per Claude account
  instead of one each. Each account gets an encrypted `usage` sync row with the newest reading, the
  shared poll plan, the failure state and a request ledger; a machine about to fetch first reads
  it, adopts a fresher reading, takes a lease so only one machine fetches, and writes its result
  back. A 429 on one machine parks the others for the same deadline, an account active on any
  machine keeps the active cadence everywhere, and every account is capped at 24 fetches an hour
  across machines. Without the share (signed out, offline), a machine that saw others poll an
  account in the last hour polls it that much less often. `list --json` marks such readings with
  `usageFromOtherMachine`; the macOS and Windows apps say "on another machine" next to the reading's
  age. Needs the server migration `20261127000000_sync_rows_usage.sql`.
- `haryx sync profile push|pull|list|remove`: setup profiles on the server, encrypted (secrets
  redacted, no history; three at most).
- `haryx account delete`: deletes the HaryX account and everything synced.
- macOS and Windows apps: a HaryX Account pane (sign in, unlock, sync, change passphrase, sign out,
  delete), automatic sync every 15 minutes and after a synced preference changes, and "On your other
  machines" in Accounts.
- macOS and Windows apps: HaryX sign-in lives in the dashboard sidebar's footer, a dropdown of the
  ways to sign in (GitHub or Google). Signed in, the footer shows the account and
  sync state, with Account & Sync and Sign Out in its menu.
- Account groups: `haryx group <num|email|alias> <name>` adds an account to a group, and an account
  can be in several (up to 16); `--remove <name>` takes it out of one, `--unset` out of all, and no
  account lists the groups. `haryx group --rename <old> <new>` renames a group on every account in
  it (a name of another group merges the two), and `haryx group --delete <name>` takes every
  account out of it; the accounts stay. Names are up to 32 characters and match ignoring case. Automatic
  switching (rotation, `best`, `next-available` and `haryx auto`) prefers accounts that share a
  group with the active account, ungrouped accounts counting as a group of their own, and leaves
  them only when none can take over, saying so in its warnings; `switch <num>` is unaffected. The
  groups show in `list`, and in `list --json` as `groups` (with `group`, the first, for older
  readers); they travel with export/import and sync. A machine on an older HaryX sees and edits only
  an account's first group; its change joins the front of the list and keeps the others. Continuing
  a stuck session on the best account (`haryx ai sessions continue --to best`, and the apps'
  Continue on…) prefers the session's groups the same way.
- macOS and Windows apps: groups. The Accounts pane shows a collapsible section per group, an
  account in several groups showing in each; Next in line and "Claude as…" are grouped. A New Group
  button (toolbar on macOS, footer on Windows) names a group and ticks its accounts in one go; a
  card's right-click menu and the menu bar / tray flyout account menu have a Groups menu (tick a
  group to add or remove it, New Group…, Remove from All Groups); and the details panel's Groups
  field lists the account's groups, each with a remove button, and adds one. A group's section
  header has Rename Group… and Delete Group… (its … button, and right-click on macOS); Delete asks
  first and says how many accounts it changes. Group changes sync to your other machines within a second or
  two (when sync is on), rather than at the next 15-minute sync. The Windows app gained
  a card right-click menu for this. From the tray flyout, New Group… opens the dashboard on that
  account rather than the dialog, as the flyout has no room for it.
- macOS and Windows apps: the Accounts pane filters by group (a group, or Ungrouped) and by status
  (On: in rotation, Off: held out of rotation). On macOS it is the toolbar's Filter menu; on
  Windows, the Group and Status pickers above the cards. While a filter is on, the pane says how
  many accounts it shows and offers Clear. Filters are per window and are not saved or synced.
- macOS and Windows apps: the account in use has its own wider card above the others, with a
  larger mascot and 5-hour figure and a cyan "In use" by its name; the grid below holds only the
  accounts you can switch to. An Off account (held out of rotation) steps back: a lighter card, a
  pause mark before its name, its usage as one line, and Turn On in place of Switch. Switch is now a
  secondary button, so cyan stays on the live account. On macOS the Set Up/Open Desktop button on
  the grid cards is an icon (its title in the tooltip), and Off accounts no longer show a wake note.
- macOS and Windows apps: a click on empty space in the Accounts pane closes the account's details
  panel, and the panel opens and closes with the cards moving alongside it instead of jumping
  (instant with Reduce Motion). Cards keep one width: the panel changes how many fit in a row, not
  how wide they are.

- Will the week last: `haryx list --json` gains `rotation`, a verdict over the accounts auto-switch may
  use (in rotation, not quarantined, subscription accounts, each up to its weekly switch line):
  their room left, the fleet's burn rate (measured over the last 72 h of kept readings, else each
  account's average since its reset), the next reset, and when the pool runs dry within the week.
  `haryx list` ends with the same verdict in one line.
- Apps (macOS and Windows alike), Usage: the page opens on that verdict ("The week lasts" or "Runs
  dry Sat 10:28") and one row per account with its Week Tide, weekly %, pace and reset; a row opens
  the account's details. It works with usage history off. The breakdown follows under "Where it
  went", where the range and API cost controls now apply.
- Apps, account cards: the weekly bar is now the Week Tide, the week so far as a curve against the
  pace diagonal (stretches with no readings dashed). Cards are about 13 pt taller.

### Changed

- Apps, Usage charts: each account keeps one fixed colour in every chart and table, with deeper
  versions on light backgrounds. No account colour is a reading colour any more (yellow and lime
  left the palette), and the active account is no longer redrawn in cyan, which recoloured past
  days after every switch.
- Apps, account cards: long names are cut in the middle, so accounts on one domain stay told apart
  (`Dep1pj.claude02` vs `Dep1pj.claude03`).
- Apps, AI section (macOS and Windows alike):
  - **Sidebar:** the AI panes now sit under three headings in sentence case:
    - Monitor: Accounts, Usage, Sessions
    - Automate: Auto-switch, Wake, Folder mappings
    - Set up: Setup profiles, AI settings, Backup & maintenance

    Windows renames Tools to Backup & maintenance, and uses drawn icons instead of text symbols.
  - **Settings wording:** settings show plain labels with a caption; the `haryx config` key is in the
    hover help. For example, `autoswitch.hysteresisPct` reads "Headroom margin (pts)".
  - **Auto-switch rules:** these settings live in Auto-switch only, and are no longer repeated in AI
    settings. On Windows, the rules are now typed controls that save as you change them, in place
    of text fields with a Save button on each row.
  - **Usage charts:**
    - A line now breaks where readings are missing, instead of drawing a straight line across the
      gap.
    - Each account keeps one colour in every chart, the active account in cyan.
    - Axis figures read 400M / 1.2B.
    - When usage history is off, a button turns it on.
  - **Continue on…** asks before it ends a session. On Windows it is a menu instead of a list that
    acted as soon as you picked an account. Windows also asks before Unmap and Forget, and errors
    stay on screen until dismissed.
  - **Layout and saving:** settings panes keep their form at 720 pt, centred, and now scroll across
    the whole window. Before, on macOS, only the form column scrolled. Wake saves as you change it.
  - **Wake:**
    - "All accounts" shows a mixed state when only some accounts are on.
    - Wake times read as relative times ("Woke 2 hr ago · next in 34 min").
    - An Off account's wake skip reads "Skipped: account is off".
  - **Backup & maintenance:**
    - "Replace accounts that already exist" replaces "--force".
    - The CLI section is titled "HaryX CLI".
    - Purge moves to its own "Erase" section at the end.
  - **Windows catches up with macOS:**
    - Shell picker, "Test: open a new shell" and "Send test notification"
    - Export picks several accounts
    - Switch and Refresh on Accounts
    - Captions at 12 px
- Apps: an Off account's card (held out of rotation) shows the same usage reading as other cards:
  the 5-hour figure with its reset, its staff and pace, and the week with its reset. Before, it
  showed only a one-line "5-hour N% · week N%". The card still steps back with a lighter fill, a
  pause mark, a dimmed mascot and Turn On. "Off: held out of rotation" now sits on the note line,
  so Off and On cards are the same height. The CLI already polled Off accounts and `haryx ai list`
  already showed their usage, so it is unchanged.
- Apps: every account card (Off ones included) tracks its weekly pace on a line under the week:
  "N pts ahead of pace · runs out Sat 10:15" in amber when the week is 5 or more points ahead (the
  run-out only when the CLI projects it will not last to the reset), else "N pts under pace" or
  "on pace". It reads the CLI's weekly `expectedPct`, so the line stays empty for the first day
  after a reset. The CLI already sent these fields; it is unchanged.
- Apps: an Off account's usage bars (on its card and in the details panel) are grey where they
  would be cyan, since cyan means live. Amber (ahead of pace, or 85% and over) and red (at the
  limit) stay, so an Off account that is being used elsewhere still stands out.
- macOS app: Use no longer quits and reopens a running Claude Desktop. Desktop opens on an account
  only from its Open/Set Up Desktop button or the panel's Desktop line. The setting is renamed
  "Claude Desktop per account", and the "Claude Desktop follows Use" roadmap item is dropped. macOS only: the Windows app has no Desktop launcher.
- Both apps: the account details panel is reorganised. A header shows the account's mascot, name,
  and state (in use, sessions running, out of rotation, sign-in needed), with Switch (⌘↩ on
  macOS), Sign In Again when it is due, and Run Claude. Then come Usage, Live Claude sessions
  (now on Windows too) and Switching (rotation, group, threshold). Mascot, alias, priority,
  position, swap and the forced switch, renamed "Switch Without Saving Current Login…", sit under a
  collapsed Advanced section. Settings save as soon as they change; text fields save on
  Return or when you leave them, and no longer lose a half-typed edit when the selection
  changes or the account list refreshes. The Windows panel has no per-account Wake toggle yet;
  Wake is set in its Wake pane.

### Removed

- Apps, Usage: the "Quota over time" chart; the week rows replace it.

### Fixed

- Both apps: the account details panel's "Weekly pace" no longer says "On track" for an account
  well ahead of pace (32% used against an expected 18%) while its week bar shows amber. It now uses
  the cards' wording and threshold: "14 pts ahead", "N pts under" or "On pace", with the expected
  percentage. The Windows panel gains the Weekly pace and Projected run-out lines macOS had.
- A running Claude session started with plain `claude` picks up a switched account by itself, so
  the apps no longer call it stuck after a switch, and macOS no longer notifies "N sessions stopped
  on account A" after an auto-switch. Only a session started with `haryx run` (tied to its account)
  is offered Continue on…. `haryx ai sessions continue` no longer restarts a session on the account
  it already runs as.

## [0.1.6] - 2026-11-25

### Added

- macOS app: a Sessions section (after Usage) listing every running Claude Code session across accounts, newest first, with its account, folder, pid, how long it has run, "out of quota" when it is stuck, and Continue on…, plus a Run Claude button per account, as on Windows.
- macOS app: Wake shows each account's last wake, next due and last result, and the recent wake events, as on Windows.
- macOS app: a Diff button on a saved setup profile, comparing it with the live `~/.claude`, as on Windows.
- macOS app: Import from cswap in Backup & Maintenance (haryx backend only), as on Windows.
- macOS app: Hide routine checks over the auto-switch log, on by default, as on Windows.
- Windows app: Warp as a terminal choice, as on macOS. It opens through a launch configuration in
  Warp's data folder and runs in Warp's own shell (PowerShell unless changed in Warp).
- `haryx ai doctor` (and `--json`) says whether Claude Code is installed and signed in, and how to
  fix it; `claude` is also found outside PATH (the native installer's `~/.local/bin`,
  `~/.claude/local`, Homebrew and `/usr/local/bin`, and npm's folder on Windows).
  Both apps show a banner on Accounts and in the menu bar panel / tray flyout while something is
  wrong, with Install Claude Code (a terminal running Anthropic's installer: `install.sh` on macOS,
  `install.ps1` on Windows), Open Claude to Sign In, and Check Again.
- Both apps: a Theme setting (System, Light, Dark). macOS: App Preferences, applied to the
  dashboard and the menu bar panel. Windows: Preferences, applied to the title bars and both windows.
- Windows app: Sign In Again and Sign in new account open HaryX's own sign-in window, as on macOS (the sign-in link with Open and Copy, live status, a field for the code the sign-in page shows), instead of a terminal. A terminal is offered only if that window cannot start.
- Windows app: a switch for the tray mascot (Show the active account's mascot in the tray), which
  had a preference but no way to turn it on.
- macOS only (Windows has no Desktop launcher yet): each account card has a Claude Desktop button, Set Up Desktop until that account has
  signed in to Desktop, then Open Desktop. The account menus offer Set Up Claude Desktop too. Neither
  switches Claude Code.
- Windows app: pixel mascots on every account card, the tray flyout's rows and the inspector, with
  the macOS moods (walking while Claude runs, tired at 90%, asleep when held out, "!" when signed
  out) and a per-account species and colour picker; the tray mascot uses the same choice. Both
  apps' folder mappings lists show them too.
- Windows app: a Folder mappings pane (AI group, after Wake), as on macOS: mapped folders with
  their account's mascot, Run Claude in one, Unmap, and Choose folder and map… for an account.
  The tray flyout's terminal menu lists mapped folders, one click runs Claude there.
- Windows app: Move to slot and Swap with… in the account inspector, as on macOS.
- Windows app: Force Switch, as on macOS: in the inspector (it asks first) and in the flyout's
  account menu.
- Windows app: Run Claude in folder… in the inspector (as that account) and Claude in folder… in
  the flyout's terminal menu (the active account), as on macOS.
- Windows app: clicking an account in the tray flyout opens its menu, as on macOS: Info (the
  dashboard with that account selected), Sign In Again…, Switch, Force Switch, Remove….
- Windows app: Sign In New Account… in the flyout's terminal menu, as on macOS.
- Windows app: a "Claude session finished" notification for sessions that ran 1 minute or
  longer, on by default, with its switch in AI settings, as on macOS.
- Windows app: Open data folder and Show log (`haryx.log`, selected in Explorer) in Tools, as on
  macOS.

### Changed

- macOS app: CLI Settings is now AI Settings and also holds the usage refresh, menu bar reading and
  mascot, Terminal, Claude Desktop and Notifications settings, which moved out of App Preferences.
  App Preferences keeps launch at login, the terminal command and the CLI path.
- Windows app: Settings moved into the AI group as AI settings (usage refresh, tray mascot,
  terminal, start folder, notifications, haryx settings). A new HaryX › Preferences keeps start with
  Windows, Theme and the haryx path.

### Fixed

- macOS app: a Desktop folder that exists but never signed in offers Set Up Desktop, not Open.

## [0.1.5] - 2026-11-24

### Added

- A project site (Astro, in `site/`) deployed to GitHub Pages: what HaryX does, an animated
  roadmap, platforms, and a one-line install for macOS and Windows.
- Usage history. `haryx ai usage [report|quota|summary]` shows tokens and what they would cost at
  API prices (as of a dated price table) by account, project, session, model or day, and the
  5-hour/weekly readings over time, read from Claude Code's transcripts and kept on this machine
  (no conversation text). The first run asks whether to read past transcripts or start from now;
  `history.keepDays` (30, 90 by default, 365, or 0 for forever) sets how long it is kept. The
  macOS app adds AI › Usage: quota-over-time and per-day charts, top projects and sessions, and an
  optional weekly summary notification; the Windows app adds the same Usage pane (SVG charts) and
  weekly toast.
- Continue a session on another account. `haryx ai sessions continue <pid|id> [--to N|best]` ends
  a Claude Code session (a normal termination request, waiting up to 10 s; on Windows you close
  the window) and resumes the same conversation on another account in its folder. Both apps add
  "Continue on…" to each running session, mark sessions stopped on an exhausted account, and show
  "N sessions stopped on account X — Continue on Y" in the menu bar panel / tray flyout. After an
  auto-switch the macOS app also notifies about sessions left on the exhausted account.

- macOS app: Export… on an account card's right-click menu opens Maintenance › Export with that
  account ticked. The export list there is now a checklist, so any set of accounts can go in one
  file (Select All / Select None).
- `haryx ai export PATH --account 1,3` takes several comma-separated numbers or emails.
- macOS app: HaryX › About & Updates shows the app and CLI versions and the latest release notes,
  and updates HaryX in place. Choose Install automatically (download in the background, install on
  quit or Restart Now), Notify me (the default: a daily check and an "is available" row in the menu
  bar) or Only when I check; Skip This Version hides one release. Each download is checked against
  its SHA-256 and the app's signature first; the bundled haryx updates with the app. When HaryX
  cannot write to its own folder it opens the disk image in Finder instead.
- Windows app: HaryX › About & updates, with the same three update modes, release notes, and an
  "is available" row in the tray flyout. The checked installer runs silently once HaryX quits (a
  per-user install, no admin prompt) and HaryX reopens.
- `haryx upgrade --check [--json] [--refresh]` reports the latest GitHub release: its version,
  notes and the app and CLI downloads for this machine. The apps use it for their own updates.
- `haryx upgrade` updates a standalone install (a release tarball unpacked by hand) in place: it
  downloads this platform's tarball, checks its SHA-256 and that the new binary reports the new
  version, then swaps it in. The haryx inside the HaryX app says it updates with the app.
  `haryx upgrade --download-app DIR [--json]` downloads and checks this machine's app installer
  (the Windows app uses it).

### Changed

- macOS app: auto-switch keeps its on/off state across quit and relaunch. Left on, it starts again
  when HaryX reopens; "Always start when HaryX launches" still forces it on.

## [0.1.4] - 2026-11-24

### Added

- macOS app: "Claude Desktop follows Use" (Preferences › Claude Desktop, off by default). Pressing Use
  quits a running Claude Desktop normally and reopens it on that account's own Desktop folder, so
  Desktop and Claude Code sign in as the same account. Each account signs in to Desktop once with
  Set Up Desktop in the menu bar panel, whose Desktop line also shows when Desktop was left on
  another account (auto-switch and AI Wake never quit Desktop). Asks before quitting, with "Don't
  ask again". A folder signed into another account is left alone. Each folder takes about 750 MB.
- `haryx ai desktop status [--json]` and `haryx ai desktop path ACCOUNT`: each account's Claude
  Desktop data folder, keyed by account UUID, and which account it is signed into.

- HaryX for Windows: a tray app over the `haryx` CLI (Tauri 2). The flyout shows the active account's
  5-hour reading and the next accounts with Use; the dashboard has accounts, running sessions,
  auto-switch with its live log, wake, setup profiles, tools and settings. Toasts for switches,
  usage, sign-in and resets (the macOS rules), launch at login, terminals (Windows Terminal,
  PowerShell 7, Windows PowerShell, Command Prompt, Git Bash), and the account mascot in the tray.
  Installs per user with `irm .../scripts/install.ps1 | iex`; winget manifests are in each release.
- The `haryx` CLI runs on Windows: the store is `%LOCALAPPDATA%\haryx`, saved logins are sealed
  with DPAPI for your Windows user, folders are shared through junctions (files through symlinks
  when Developer Mode allows), `claude` is found through PATHEXT (`claude.exe` or npm's
  `claude.cmd`), and `haryx ai wake install` registers a per-user Task Scheduler task. Releases
  carry x64 and ARM64 Windows binaries, wheels and npm support.
- `haryx ai sessions [--json]`: every running Claude Code session and the account it runs as, read
  from Claude Code's own session records (contract: `packages/contracts/haryx/sessions.json`).
- `haryxw`, a build of haryx without a console window (Windows releases only), used by the wake
  task. Leading `--env NAME=VALUE` pairs set the store variables a scheduled task cannot carry.

- macOS app: a "Not saved" notice in the bottom-right corner of the Config and Auto-switch panes
  while a typed setting has not been saved with Return, so a value like the auto-switch threshold
  is no longer silently lost. Esc puts the field back to the stored value.

### Fixed

- A profile rollback on Windows refused to run instead of deleting a link it could not put back.
- Included folders in setup profiles were refused on Windows as "outside your home folder" because of
  the drive prefix.

## [0.1.2] - 2026-11-24

### Added

- `scripts/install.sh`: installs or updates the macOS app with one `curl … | sh` command. It checks the
  DMG's SHA-256, replaces an older copy safely and opens the app without the Privacy & Security
  approval a browser download needs.
- `haryx ai wake`: starts an account's next 5-hour window right after the last one resets, with one
  1-output-token request. Opt in per account (`on`/`off`, or `all`), set quiet hours and a weekly cap
  (`config`), and install a LaunchAgent that checks every minute (`install`). Checks with nothing due
  read local files only; a failed login sends one macOS notification.
- macOS app: Wake controls — a Wake pane (background check, quiet hours, weekly cap, per-account
  switches) and a Wake section in each account's inspector.
- macOS app: the menu bar panel's Dashboard button has a dropdown that opens the dashboard on any
  section (AI: Accounts, Auto-Switch, Wake, Folder Mappings, Setup Profiles, CLI Settings, Backup &
  Maintenance; HaryX: App Preferences).
- macOS app: refresh buttons (menu bar, Accounts, Setup Profiles) spin and disable themselves while
  a refresh runs; Reduce Motion pulses instead.
- macOS app: hovering a "Next in line" row in the menu bar panel shows its full email at once in a
  small label under the row (above it for the last row); hovering the active account shows its
  email (and alias) as help.
- macOS app: an "All accounts" switch at the top of the Wake page's account list turns wake on or
  off for every account at once (`haryx ai wake on all` / `off all`) and shows how many are on.
- macOS app: a weekly bar (Week %, its reset and a pace tick) under the 5-hour reading on every
  dashboard card and on the active account in the menu bar panel.

### Changed

- macOS app: redesigned to the HaryX brand. The menu bar panel reads the active account like a tide
  table (large 5-hour %, reset clock, a flat usage staff with a pace tick, time left drawn as length)
  over a "Next in line" table in switch order, with a one-click "Switch to …". Dashboard cards follow
  the same reading. Space Grotesk (bundled, OFL) for the wordmark and large numbers, a deep Electric
  Cyan app accent, flat fills instead of gradients.
- macOS app: the menu bar shows the Wing H mark (with a dot while the active account runs a
  session) by default. The animated mascot is now opt-in: Preferences → "Show animated mascot in
  the menu bar" (off by default; its walk timer runs only while the active account runs a session).
- macOS app: idle cost cut — mascots stop while the dashboard is covered or minimized, and the
  session scan slows to every 15 s while nothing is on screen. Measured idle: ~0.1% CPU and 22 MB
  footprint on a fresh launch (was ~6% and 111 MB on a long-running build).

### Fixed

- macOS app: opening the dashboard while it is minimized brings it back.
- macOS app: the hover highlight in the menu bar panel's "Next in line" table covers the whole row,
  and a click anywhere on the row opens the account's menu. Rows have a small side inset, and each
  one shows a visible "Use" button instead of a hover-only text link.
- macOS app: the dashboard title bar keeps one height in every section, so the window buttons and
  content no longer shift when you change sections.
- macOS app: the thin cyan time-left line under the 5-hour bar is gone from the panel and the cards.
- `haryx ai wake`: an account whose wake started a window is not woken again every 15 minutes
  while the usage reading still shows 0% with no reset time; the reset from the wake's reply is
  kept until it passes. Turning wake off and on again no longer skips the 15-minute retry wait.
- macOS app: the menu bar panel's Resets column shows the reset of a window a wake just started
  instead of "not started".
- macOS app: the menu bar panel closes when you click another app, switch apps (⌘-Tab, Dock) or
  bring the dashboard forward, like system menu bar panels.
- macOS app: the whole account card is clickable, including its edges and empty space.
- macOS app: account cards keep one height when an account needs a re-login.

## [0.1.1] - 2026-11-23

### Changed

- Account, usage and session commands now live in the `ai` section: `haryx ai list`,
  `haryx ai switch 2`, `haryx ai tui`, `haryx ai watch`, and so on. `haryx --help` lists the
  sections; `haryx ai help` lists the commands. Hints and help text use the `ai` form.
  The cswap spellings without `ai` (`haryx list`, `haryx --list`) keep working, so scripts written
  for `cswap` are unaffected. Bare `haryx` in a terminal still opens the dashboard.
- macOS app: the menu bar panel and the dashboard sidebar group everything about AI coding
  accounts under an **AI** section; the sidebar's app preferences sit under **HaryX**.

### Added

- `haryx ai profile` moves a Claude Code setup between machines: `list`, `show`, `save`, `export`,
  `import`, `apply`, `diff`, `delete`, `rollback`. A profile carries skills, hooks, MCP servers,
  plugins (`--plugins ref|bundle`), memory files, other `~/.claude` entries and history
  (`--no-history` to leave it out); credentials, signed files, the whole `~/.claude.json` and caches
  are opt-in. Home paths are made portable, secrets are redacted or encrypted with a passphrase
  (`--secrets redact|encrypt`), imported files are checked entry by entry, everything that can run
  code is listed for confirmation, `--prune` removes local extras (never history), and every apply
  is backed up for `rollback`.
- macOS app: **Setup Profiles** section to browse, save, export, import and apply profiles, with
  the dry-run plan shown before applying.
- macOS app: the DMG build offers on first launch to install the bundled `haryx` command in
  `/usr/local/bin` or `~/.local/bin` (Preferences › Terminal command later).

- `haryx ai login [NUM|EMAIL|ALIAS] [--slot N] [--alias NAME] [--sso]`: signs a managed account in
  again (fixes "re-login needed") or adds a new account, by running Claude Code's own
  `claude auth login` in an isolated profile. The active login is left untouched. It exists only as
  `haryx ai login`: the top-level `haryx login` is kept for a future HaryX account.
- macOS app: **Sign In Again** on accounts that need a re-login, and **Sign In New Account**, in
  the account inspector, the menu bar Terminal dropdown and the dashboard toolbar. The menu bar's
  AI section has a **+** button that signs in a new account.
- macOS app: sign-in runs in the background in its own window, which shows the sign-in link
  (Open / Copy), a field to paste the code, the live output and the outcome. Closing the window
  cancels the sign-in.

### Fixed

- The "re-login needed" hint now points at `haryx ai login` instead of `haryx add`.

## [0.1.0] - 2026-11-23

First release: the `haryx` CLI (a Rust port of claude-swap, drop-in compatible with `cswap`) and
the HaryX macOS menu bar app.

[Unreleased]: https://github.com/conghai20/haryx/compare/v0.7.2...HEAD
[0.7.2]: https://github.com/conghai20/haryx/compare/v0.7.1...v0.7.2
[0.7.1]: https://github.com/conghai20/haryx/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/conghai20/haryx/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/conghai20/haryx/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/conghai20/haryx/compare/v0.5.3...v0.6.0
[0.5.3]: https://github.com/conghai20/haryx/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/conghai20/haryx/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/conghai20/haryx/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/conghai20/haryx/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/conghai20/haryx/compare/v0.3.17...v0.4.0
[0.3.17]: https://github.com/conghai20/haryx/compare/v0.3.16...v0.3.17
[0.3.16]: https://github.com/conghai20/haryx/compare/v0.3.15...v0.3.16
[0.3.15]: https://github.com/conghai20/haryx/compare/v0.3.14...v0.3.15
[0.3.14]: https://github.com/conghai20/haryx/compare/v0.3.13...v0.3.14
[0.3.13]: https://github.com/conghai20/haryx/compare/v0.3.12...v0.3.13
[0.3.12]: https://github.com/conghai20/haryx/compare/v0.3.11...v0.3.12
[0.3.11]: https://github.com/conghai20/haryx/compare/v0.3.10...v0.3.11
[0.3.10]: https://github.com/conghai20/haryx/compare/v0.3.9...v0.3.10
[0.3.9]: https://github.com/conghai20/haryx/compare/v0.3.8...v0.3.9
[0.3.8]: https://github.com/conghai20/haryx/compare/v0.3.7...v0.3.8
[0.3.7]: https://github.com/conghai20/haryx/compare/v0.3.6...v0.3.7
[0.3.6]: https://github.com/conghai20/haryx/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/conghai20/haryx/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/conghai20/haryx/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/conghai20/haryx/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/conghai20/haryx/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/conghai20/haryx/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/conghai20/haryx/releases/tag/v0.3.0
