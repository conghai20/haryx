# Gemini CLI and Antigravity CLI accounts — plan

Status: **shipped** in 0.3.12 (2026-12-05, PR #33): Gemini CLI and Antigravity CLI on the CLI,
sync, the HaryX API kinds (deployed in 0.3.11), macOS and Windows. Antigravity account names
sync (task 7, `provider-account` rows, unreleased). Still to do: a hand test on Windows.

Task 0 results (macOS, agy 1.5.23 from Homebrew, owner's two Google accounts, 2026-12-04):
- `agy --app_data_dir=NAME` puts the whole profile in `~/.gemini/NAME/`; with
  `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` the sign-in is the file `antigravity-oauth-token` there.
- Two profiles stayed signed in as two different accounts side by side; `agy usage --json` in each
  gave that account's own quota. The global keyring item (`gemini` / `antigravity`) was not
  modified (its date stayed 2026-05-26).
- Signed out, `agy usage` prints "Please sign in" and creates nothing.
- The usage JSON has no email; agy's own log in the profile does (`applyAuthResult: email=…`), so
  HaryX reads it from there. The token file is never opened.
- (b) transcript tokens and (c) were not checked: Antigravity shows quota only, as the outcome
  rules allow.

Changed from the plan while building:
- `--provider gemini` hands the rest of the line to a parser of its own (`Command::Gemini`), rather
  than a `provider` field on every command: Gemini has its own short command set, and the Claude
  commands are untouched. No `HARYX_PROVIDER` variable; nothing needed it.
- The list contract has no `usage` field for Gemini (it is Claude's quota shape); `email` and
  `quota` stay, null, for Antigravity later. Fixture: `packages/contracts/haryx/gemini-list.json`.
- One sync row per Gemini account (`provider-credential`, alias included). `provider-account` is
  allowed by the server (0.3.11) and carries Antigravity names (`sync/antigravity.rs`).
- `remove` deletes the stored key first, so a refused delete changes nothing.

## Problem

HaryX manages several Claude Code accounts. A user who also codes with Google's tools has no
equivalent. Since 2026-06-18 Google splits those tools in two:

- **Gemini CLI** (`gemini`, open source) now serves only API-key, Vertex AI and company Code
  Assist users. Personal and Google One sign-ins moved to Antigravity.
- **Antigravity CLI** (`agy`, closed-source Go binary) serves personal Google sign-ins: Free,
  AI Plus, AI Pro, Ultra. Its quota is a weekly limit, plus a five-hour limit on Pro and Ultra.

Decided with the owner (2026-12-04): support **both**. The first release covers **accounts, active
account and `run`**, **usage history** and **sync**, shown as **provider tabs**, with Claude as the
default everywhere. No auto-switch.

## What the research established

Gemini CLI (source at `google-gemini/gemini-cli` main `d2d10b9`):

- `GEMINI_CLI_HOME` (since 0.25.0) relocates the whole user `.gemini` directory: settings, `.env`,
  `tmp/` sessions and `projects.json`. The variable names the **parent** of `.gemini`
  (`core/src/utils/paths.ts:22-28`).
- Auth is chosen by `security.auth.selectedType` in `settings.json` (`gemini-api-key`,
  `vertex-ai`, …). Interactive mode requires it, and an env var alone is not enough
  (`cli/src/ui/auth/useAuth.ts:96-107`). The key itself comes from `GEMINI_API_KEY` or the OS
  keychain. Vertex reads `GOOGLE_CLOUD_PROJECT` plus `GOOGLE_CLOUD_LOCATION`, or `GOOGLE_API_KEY`
  (express mode).
- The keychain item (`gemini-cli-api-key` / `default-api-key`) is **global and not separated per
  home**. HaryX therefore passes keys through the environment and never through that item.
- Sessions are JSONL at `<home>/.gemini/tmp/<project>/chats/session-*.jsonl`. Each `gemini`
  record carries `model` and `tokens {input, output, cached, thoughts, tool, total}`. A record can
  appear twice, and the last copy wins (`chatRecordingService.ts:1068-1181`). Older releases wrote
  a single `session-*.json` file.

Antigravity CLI (`agy` 1.5.24, docs at antigravity.google; the binary was read with `strings`,
never run):

- The login sits in **one global OS-keyring item** (`gemini` / `antigravity`) that is not
  separated per directory (issues #1833, #1695). `AGY_CLI_FORCE_FILE_TOKEN_STORAGE` moves it to a
  file. The flag `--app_data_dir` (relative paths only) is undocumented; a third-party wrapper
  (`iamdin/agyx`) uses both to keep one profile per account. **Unconfirmed by us.**
- Quota is readable through a supported interface: `agy usage --json` (1.5.22+) and the
  statusLine JSON.
- Token counts are documented for headless output (`-p --output-format json`). Whether the
  interactive transcripts (`<appData>/brain/<id>/.system_generated/logs/transcript*.jsonl`) record
  tokens is **unconfirmed**.
- Terms (antigravity.google/terms) forbid "using entitlements or credentials (such as OAuth
  tokens) … directly within third-party software". They permit "running the unmodified
  Antigravity harness through its supported interfaces". Gemini CLI's terms say the same about
  its OAuth credentials.

So: **HaryX never reads, copies or syncs a Google OAuth token.** For Antigravity it only owns
profile folders and launches the unmodified `agy` in them. Each machine signs in to Antigravity
itself, the same rule as Claude browser logins today.

## User-facing flow

**Gemini CLI.** The user runs `haryx ai --provider gemini add-key --alias work` and pastes an API
key (or `add-vertex --project P --location L`). The key is stored encrypted like a Claude API-key
account. `haryx ai --provider gemini list` shows each account with its alias, kind and key ending
(`…a1F3`). `switch work` makes `work` the account a plain `gemini` uses, by writing HaryX-managed
lines into `~/.gemini/.env` and `selectedType` into `~/.gemini/settings.json`. `run work` opens
`gemini` as `work` in the current folder without touching the default. Usage shows tokens and an
estimated API cost per account, project and model. In the apps, a **Claude | Gemini |
Antigravity** switch at the top of the AI section filters Accounts and Usage the same way.

**Antigravity.** `haryx ai --provider antigravity add --alias personal` creates a profile and
opens `agy` in it, so the user signs in with Google in Antigravity's own flow. `run personal`
opens `agy` as that account. `list` shows each profile's email, read from `agy`'s own supported
output, plus its quota from `agy usage --json` when the user opens the list. That call runs on
demand only, with no background polling. A plain `agy` outside HaryX keeps its own single login
and is not switched (see Risks).

**Failures.** If `gemini` or `agy` is missing or too old, `doctor` says so with the install
command. A revoked key shows "key rejected" on the next `run`, taken from gemini's own exit. A
signed-out Antigravity profile shows "Sign in again", which reopens `agy` in that profile.

## Contract (written once, before any surface)

Additive. `schemaVersion` stays 1, and an old app reading new output sees Claude data exactly as
before.

- `haryx ai list --json` (Claude): each account gains `"provider": "claude"`.
- `haryx ai --provider gemini|antigravity list --json` keeps the same envelope. Each account has:
  - `num`, `alias`, `active` (bool), `provider` (`"gemini"`|`"antigravity"`).
  - `credential`:
    - Gemini: `"api_key"` or `"vertex"`.
    - Antigravity: `"google"`.
  - `keyHint` (string|null, last 4 characters; Gemini only).
  - `email` (string|null; Antigravity only, null until signed in).
  - `vertex` (`{project, location}`|null).
  - `quota` (null for Gemini). For Antigravity it is an array of
    `{bucket, remainingFraction|null, resetsAt|null}`, or null when not read or signed out.
  - `usage` stays `null`. That is the Claude quota shape, and these providers don't use it.
- `haryx ai --provider … usage --json`: the existing report shape plus `"provider"`. Cost is
  `null` for models missing from the price table, and for Antigravity, which is billed by plan.
- Fixtures: `packages/contracts/haryx/accounts-gemini.json`, `accounts-antigravity.json`,
  `usage-report-gemini.json`.

## Design

**Seam.** A `Provider` enum (`Claude | Gemini | Antigravity`) in `haryx-core`. It is parsed once
from `--provider` (or `HARYX_PROVIDER`) in `parse_ai`, before the first-word dispatch, and carried
on `Invocation`. Claude stays the default and its code paths are untouched: `session_manager.rs`,
`switcher/perform.rs` and `running.rs` are not generalized. The new providers live in a new
module `haryx-core/src/provider/` with `gemini.rs` and `antigravity.rs`, and reuse what is
already generic:

- the `sequence.json` store and `Switcher` with a different root, `<store>/providers/<name>/`;
- the encrypted per-slot backup (`credentials/backup.rs`);
- the sync engine;
- the `usage_history` index and report;
- `printer` and `json_output`.

A command that doesn't apply to a provider (`auto`, `wake`, `sessions`, `profile`, `desktop`,
`statusline`, `map`) exits 2 with "not available for Gemini". It never silently does the Claude
thing.

**Gemini `run`.** Each account gets a home at `<store>/providers/gemini/homes/<num>/`, used as
`GEMINI_CLI_HOME`. Its `.gemini/` holds:

- symlinks to the user's shared items in `~/.gemini/`: `extensions/`, `commands/`, `GEMINI.md`,
  `skills/`;
- a `settings.json` copied from `~/.gemini/settings.json` on every run, with
  `security.auth.selectedType` set to this account's kind.

The key goes in through the environment only (`GEMINI_API_KEY`, or the `GOOGLE_*` set). The run
unsets the other provider variables so a stray shell export can't win. Sessions then land in the
account's own `tmp/`, so usage needs no attribution guesswork. The home is the same idea as
Claude's per-account profile folder, at a fraction of the size.

**Gemini `switch`.** It rewrites only HaryX's own lines in `~/.gemini/.env`, between
`# haryx:begin` and `# haryx:end`; the user's other lines are kept. It also sets
`security.auth.selectedType` in `~/.gemini/settings.json`, with the same atomic write and backup
as `fsutil`. It warns when a project `.env` or a shell `GEMINI_API_KEY` will override the choice,
since gemini loads the nearest `.env` first. Sessions under the default `~/.gemini` are
attributed to the account active when they started, using the switch log that `attribution.rs`
already parses.

**Antigravity profiles.** Each account gets a profile at `~/.gemini/haryx-agy-<num>/`, registered
in `<store>/providers/antigravity/accounts.json`, and `agy` is launched with
`AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` and `--app_data_dir=haryx-agy-<num>` (task 0). HaryX:

- never opens the token file;
- `remove` deletes the whole profile folder;
- reads the email from agy's own log in the profile (`applyAuthResult: email=…`) and the quota
  from `agy usage --json` run inside it.

**Sync.** Two new row kinds, `provider-account` and `provider-credential`, with the provider name
inside the encrypted body. The server learns nothing about which tools a user has.
- Older clients receive these rows but ignore them. They load rows of any kind, but only act on
  `account` and `credential` (`sync/mod.rs:467, 572`). Reusing those two kinds would be unsafe: an
  older client would add a Gemini key as a Claude account.
- `provider-credential` carries Gemini API keys and Vertex settings only, end to end encrypted
  like Claude API keys today.
- Antigravity syncs **the alias only** (it has no order field): each machine signs in to
  Antigravity itself. A row is `{provider, email, alias?}`, keyed by an HMAC of the lowercased
  email, so a name syncs only between machines signed in to the same Google account, and a row
  only the server has creates nothing. Two local profiles with one email sync the lowest number.
- The server needs:
  - migration `0007_sync_provider_kinds.sql`, which replaces `sync_rows_kind_check` with a list
    that has the two kinds added;
  - the same two kinds in the allowlist in `server/api/internal/sync/rows.go:26`.

  This only adds kinds. Rollback: delete those rows, then restore the old constraint.

**Pricing.** Gemini model prices go in `usage_history/pricing.rs`, from Google's published
price page, with the source URL and date in a comment. A model missing from the table shows
tokens with no cost, never a guessed price. For cost, `input` already includes `cached` and
`output` excludes `thoughts` (from the source).

## Tasks

Model tags follow the Model Selection Strategy in the global performance rules; `[gate]` marks a
go/no-go point.

0. `[independent][opus][gate]` **Spike, with the owner on this Mac and two Google accounts.**
   (a) Install `agy`; check that two profiles with file token storage stay signed in as two
   different accounts side by side, and which launch form (`--app_data_dir`, `HOME`) does it on
   macOS. Repeat on Windows (owner's PC). (b) Run one interactive `agy` turn and check whether
   `transcript.jsonl` records tokens. (c) Check that `gemini` 0.25+ under a HaryX home with
   `selectedType` and an env key starts without prompting.
   **Outcome rules:**
   - If (a) fails, Antigravity drops to launch-only: one account, `run` and quota, no profiles.
     The plan is amended and comes back to you.
   - If (b) fails, Antigravity usage history is limited to `agy usage` quota, with no token
     history.
   Verification: written results appended to this doc.
1. `[depends: 0][sonnet]` Contract fixtures (above) and tests that pin them in
   `cli/crates/haryx/src/commands/accounts.rs`. Verify: `cargo test`.
2. `[depends: 1][sonnet]` `Provider` enum, `--provider` / `HARYX_PROVIDER` parsing in
   `cli/mod.rs`, `Invocation.provider`, dispatch, and the "not available for …" exit for
   commands that don't apply. Verify: `cargo test -p haryx cli::`.
3. `[depends: 2][opus]` `provider/gemini.rs`: store, `add-key`/`add-vertex`, `list`, `alias`,
   `remove`, `switch` (managed `.env` block and `selectedType`), `run` (per-account home,
   symlinks, env scrub). Unit tests use temp homes, including a user `.env` with other lines that
   must survive. Verify: `cargo test -p haryx-core provider::gemini`, then a manual `run` on this
   Mac with a real key.
4. `[depends: 0,2][opus]` `provider/antigravity.rs` per the spike's outcome: `add` (create
   profile, launch sign-in), `list` (email and quota via `agy usage --json`, with a timeout),
   `run`, `remove`. Verify: `cargo test`, then manual sign-in of two accounts.
5. `[depends: 3][sonnet]` Usage history: a Gemini JSONL parser (last copy of an id wins, legacy
   `.json` read too), the Gemini price table, and a provider filter in the report. If the spike
   allows, an Antigravity transcript parser too. Fixtures come from real session files with
   content stripped. Verify: `cargo test -p haryx-core usage_history`.
6. `[independent][sonnet]` Server: migration `0007` plus the allowlist, with a test that writes a
   `provider-account` row and that an unknown kind is still refused. Verify: `go test ./...` in
   `server/api`. **Deploy is a separate step that needs your go-ahead** (backup first, per the
   server-deploy memory).
7. `[depends: 3,4,6][opus]` (Gemini part and Antigravity names done) Sync items for `provider-account` / `provider-credential`. Test: two
   stores syncing through the in-memory remote; an old-client test proves those rows are left
   alone; a test proves Antigravity bodies carry no token. Verify: `cargo test -p haryx-core sync`.
8. `[depends: 3,4][sonnet]` `doctor --provider gemini|antigravity`: binary found, version (gemini
   ≥ 0.25.0, agy ≥ 1.5.22), install command. Verify: `cargo test`.
9. `[depends: 1,3,4,5][opus]` macOS app:
   - a provider picker at the top of the AI sidebar (`DashboardView.swift`);
   - `AppStore` threads `--provider` through its CLI calls;
   - the Accounts and Usage panes show the new providers, with a quota bar for Antigravity;
   - panes that don't apply are hidden;
   - "Run as…" opens a terminal with `run`.

   Decoding tests use the new fixtures. Verify: `swift build && swift test`, then a dashboard
   screenshot.
10. `[depends: 1,3,4,5][opus]` Windows app, the same scope:
    - a picker in the `Dashboard.svelte` sidebar;
    - a `provider` field in `models.rs` and `account.ts`;
    - `--provider` added in `Job::RunAs`;
    - the Accounts and Usage panes.

    Verify: `npm run check && npm test`, and `cargo test` in `src-tauri`. Hardware check by you on
    the Windows PC.
11. `[depends: 1-10][haiku]` Docs:
    - `docs/user-guide.md`, README, `docs/roadmap.md`;
    - the CHANGELOG `Unreleased` entry;
    - regenerate the landing CLI reference (`apps/landing/scripts/cli-reference.mjs`).

    Verify: `git diff` review.
12. `[depends: 1-11][fable]` Review of the merged tree and a full check on all three surfaces.

Tasks 9 and 10 can run in parallel. So can 3 and 6.

## Per surface

| Surface | Change |
|---|---|
| CLI | Everything above; `--provider` defaults to Claude, so every existing command and `--json` output is unchanged. |
| macOS app | Provider picker, Accounts and Usage panes, run-as terminal. The menu bar icon and popover stay Claude-only in this release (see Out of scope). |
| Windows app | The same as macOS. The tray icon and flyout stay Claude-only, as on macOS. |
| HaryX API | Two sync kinds (migration plus allowlist) and a deploy. |
| HaryX web | No change. It ignores kinds it doesn't know; showing these rows there is a follow-up. |

## Risks

- **Google terms.** Multiple accounts per person are not addressed either way. HaryX stays inside
  "unmodified harness through supported interfaces" and never touches OAuth tokens. The README's
  "Use within … terms" section gains a Google paragraph; nothing rotates accounts to get around a
  limit (no auto-switch).
- **Antigravity isolation rests on undocumented flags.** An `agy` update could break profiles.
  Task 0 gates this, and `doctor` pins a known-good minimum version. If profiles break later,
  `run` fails with a clear message rather than signing in as the wrong account.
- **Plain `agy` isn't switched.** Its login is one global keyring item, and swapping it would mean
  handling the token, so HaryX doesn't. Only `haryx run` (and the apps' Run as…) picks an
  Antigravity account.
- **Gemini `.env` precedence.** A project `.env` or a shell export overrides `switch`. HaryX warns
  about this but cannot prevent it.
- **Gemini format churn.** Gemini CLI has already changed its session format once
  (`.json` → `.jsonl`), so both are parsed. An unparseable line is skipped and counted in the
  report, never fatal.
- **Server deploy.** This is the only production change. It only adds kinds and goes out after a
  backup.

## Out of scope (first release)

- Auto-switch and wake for Gemini or Antigravity.
- Background quota polling and notifications for Antigravity. Quota is read only when the list
  is opened.
- Antigravity with an API key (`modelProvider: gemini`). Gemini CLI covers API keys.
- Company Code Assist (Standard/Enterprise) sign-in in Gemini CLI: it uses Google OAuth, which
  HaryX won't handle.
- Menu bar, tray, popover and flyout views of the new providers.
- HaryX web display, team share and setup profiles for the new providers.
- Running-session detection for `gemini` / `agy`.
