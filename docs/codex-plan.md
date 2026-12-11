# Codex CLI accounts — plan

Status: **shipped** in 0.3.13 (2026-12-09, PR #44) on the CLI, macOS and Windows. Still to do:
task 0, a hand test with real ChatGPT accounts (the owner doesn't have one yet), and a hand test on
Windows. The facts below were checked against the `openai/codex` source (commit 7d6f047,
2026-12-07).

Owner's decisions (2026-12-07):

| Question | Decision |
|---|---|
| How HaryX holds sign-ins | **Claude-style switching**: HaryX swaps the live Codex sign-in, so plain `codex`, the VS Code extension and the Codex app all follow the active account |
| Account kinds | ChatGPT sign-in **and** API key |
| First-release features | Limits + alerts, usage history, auto-switch, sync + handoff |
| Sync of sign-ins | **Sync everything**, ChatGPT tokens included |
| Switch while Codex runs | **Warn, then repair** |
| Reading limits of inactive accounts | **Usage API + session logs** |
| Codex keyring store | **Support it**, as well as the file store |

## Problem

HaryX manages Claude, Gemini and Antigravity accounts. Codex CLI is the most used coding agent it
doesn't cover, and the other usage trackers do (ccusage, Continuum). People with a Plus/Pro
plan and a work Business seat, or several Plus plans, switch by hand: `codex logout`, then
`codex login`, then a browser sign-in.

## What the source establishes

From `openai/codex` at 7d6f047 (paths under `codex-rs/`). Task 0 confirms them with real accounts.

- **Home.** `CODEX_HOME` (default `~/.codex`, `%USERPROFILE%\.codex`; if set it must already
  exist) holds `config.toml`, `auth.json`, `sessions/`, `archived_sessions/` and `history.jsonl`.
- **`auth.json`** (`login/src/auth/storage.rs:51`), written pretty-printed through a temp file and
  rename, with `auth.lock` held only around the write:
  `{"auth_mode": "chatgpt"|"apikey"|…, "OPENAI_API_KEY": str|null, "tokens": {"id_token": <raw JWT>,
  "access_token", "refresh_token", "account_id"}, "last_refresh": RFC3339}`. An `id_token` that
  isn't a decodable JWT makes Codex reject the whole file.
- **Store setting.** `cli_auth_credentials_store` in `config.toml` is `file` (**the default**),
  `keyring`, `auto` or `ephemeral`. A managed `requirements.toml` can override it. With `keyring`
  or `auto`, a keyring entry always wins over `auth.json`; saving to the keyring deletes
  `auth.json`; `auto` falls back to the file only when the keyring fails.
- **Keyring layouts.** Two backends, chosen by the `secret_auth_storage` feature (default **on for
  Windows, off elsewhere**):
  - *Direct* (macOS, Linux default): one generic password, service `Codex Auth`, account
    `cli|<first 16 hex of sha256(canonical CODEX_HOME)>`, value the compact `auth.json` JSON.
  - *Secrets* (Windows default): `$CODEX_HOME/secrets/codex_auth.age`, an age (scrypt passphrase)
    file holding `{"version":1,"secrets":{"global/CODEX_AUTH": <auth.json JSON>}}`; the passphrase
    sits in the keyring under service `codex`, account `secrets|<same 16 hex>`.
- **Identity** (`login/src/token_data.rs`): `email` claim, and under `https://api.openai.com/auth`:
  `chatgpt_account_id`, `chatgpt_user_id`, `chatgpt_plan_type`.
- **Refresh** (`login/src/auth/manager.rs`): `POST https://auth.openai.com/oauth/token`, JSON
  `{"client_id": "app_EMoamEEZ73f0CkXaXp7hrann", "grant_type": "refresh_token", "refresh_token",
  "refresh_reason"}`; response `{id_token?, access_token?, refresh_token?}`. Codex refreshes when
  the access token expires within 5 minutes, when `last_refresh` is older than 8 days, and on a
  401. Errors `refresh_token_expired`, `refresh_token_reused`, `refresh_token_invalidated` are
  permanent. Before refreshing Codex reloads storage and **refuses if the stored account changed**
  ("signed in to another account"), and it only writes refreshed tokens back when the stored ones
  are still the ones it used.
- **Login revokes.** `codex login` (browser, device, access token) and `codex logout` first revoke
  the refresh token already in that home. HaryX therefore always logs in to an **empty** staging
  home and never runs `logout` against a saved account. `--with-api-key` reads stdin and only
  overwrites. `-c cli_auth_credentials_store="file"` forces the file store for the staging login.
- **Usage API.** `GET https://chatgpt.com/backend-api/wham/usage` (base from `chatgpt_base_url`)
  with `Authorization: Bearer <access_token>` and `chatgpt-account-id: <account_id>`. Response:
  `plan_type`, `rate_limit {allowed, limit_reached, primary_window, secondary_window}`, each window
  `{used_percent, limit_window_seconds, reset_after_seconds, reset_at}` (unix s), plus `credits`
  and `additional_rate_limits[]`.
- **Rollouts.** `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<local time>-<uuid>.jsonl` (`.jsonl.zst`
  only with an off-by-default feature) and `archived_sessions/`. Lines are
  `{"timestamp", "type", "payload"}`:
  - `session_meta`: `id`, `cwd`, `cli_version`, `creator_account_id`, `creator_user_id`, …;
  - `turn_context`: `model`;
  - `event_msg` with `payload.type == "token_count"`: `info.total_token_usage` /
    `last_token_usage` (`input_tokens`, `cached_input_tokens`, `cache_write_input_tokens`,
    `output_tokens`, `reasoning_output_tokens`, `total_tokens`) and `rate_limits` (`limit_id`,
    `primary`/`secondary` `{used_percent, window_minutes, resets_at}`, `plan_type`).

  The `creator_*` ids attribute a session to its account directly; no switch log is needed for
  history.
- **Resume.** `codex resume <id>` opens any session by id. The picker and `--last` hide sessions
  whose creator is another account; an explicit id still works.
- **Running Codex** caches its sign-in in memory and refuses to reload a different account. Process
  names: `codex` / `codex.exe` (often `codex app-server`, also used by the VS Code extension), the
  Codex app (`com.openai.codex`, `Codex.app`; on Windows `OpenAI.Codex_*`).

## User-facing flow

```
haryx ai --provider codex add              # browser sign-in (runs `codex login` into a staging home)
haryx ai --provider codex add-key          # API key: prompt, or --stdin
haryx ai --provider codex list [--json]    # slots, active mark, plan, 5h/weekly %, resets
haryx ai --provider codex switch <num|alias>
haryx ai --provider codex run [<num>] [-- codex args]   # switch, then exec codex
haryx ai --provider codex usage [--json]   # history: tokens and API-price cost by account/project/model
haryx ai --provider codex sessions [--json] [--limit N] # recent sessions, account, limit reached
haryx ai --provider codex handoff <session-id> <num>    # switch, then `codex resume <id>`
haryx ai --provider codex remove <num> | alias <num> <name>
```

`haryx ai --provider codex` is parsed by its own parser, as `--provider gemini` is. `switch`,
`run`, auto-switch and wake behave as their Claude versions do, except where the sections below
say otherwise.

Apps: a **Codex** tab next to Gemini and Antigravity on macOS and on Windows, with:

- cards (plan, 5h and weekly bars, resets, forecast);
- switch, run as, add, add key, remove, alias;
- a usage history view.

The macOS menu bar panel and the Windows flyout gain a Codex section, unlike Gemini and
Antigravity, because Codex has real limits worth watching.

## Contract (written once, before any surface)

Additive. `schemaVersion` stays 1, and the Claude, Gemini and Antigravity output doesn't change.

- `haryx ai --provider codex list --json` uses the shared envelope. Each account has:
  - `num`, `alias`, `active`, `provider: "codex"`;
  - `credential`: `"chatgpt"` or `"api_key"`;
  - `email`, `plan` (`"plus"`, `"pro"`, `"business"`, …, or null), `keyHint` (API key only);
  - `signedIn` (bool; false after a revoked refresh);
  - `usage` (null for API keys), with `fiveHour` and `sevenDay` in the existing window shape:
    - `utilization`, `resetsAt`, `source` (`"api"` or `"log"`), `readAt`;
    - the forecast fields `expectedPct`, `projectedExhaustionAt` and `willLastToReset`, reused
      from `pace.rs`.
- `usage --json`: the shape of `usage-report-gemini.json`, with token kinds `input`,
  `cachedInput`, `output` and `reasoning`.
- `sessions --json`: recent sessions from the rollouts, each with its account (or `null`), last
  model, newest `rate_limits` reading and `limitReached`.
- Fixtures: `packages/contracts/haryx/accounts-codex.json`, `usage-report-codex.json` and
  `sessions-codex.json`.

## Design

**Seam.** Add `Provider::Codex` and a `provider/codex/` module:

| File | Job |
|---|---|
| `store.rs` | slots |
| `auth.rs` | reading, writing and identifying sign-ins |
| `live.rs` | file and keyring backends for the live sign-in |
| `switch.rs` | switching and repairing |
| `limits.rs` | the usage API and log readings |
| `history.rs` | rollout parsing |
| `refresh.rs` | refreshing tokens |

Reuse, don't copy:

- `credentials/sealed.rs` and `credentials/backup.rs` for encrypted slot copies;
- `keychain.rs` for macOS and its Windows Credential Manager counterpart;
- `pace.rs` for the forecast;
- `poll_policy` for budgets and backoff;
- `usage_history/pricing.rs` (add OpenAI prices);
- `autoswitch/` for the policy;
- `handoff.rs`, `sync/providers.rs` and `usage_share/` (see Sync).

**Slots.** `<store>/providers/codex/`:

- `sequence.json`: number, alias, kind, email, plan, account ID and `rev`;
- one sealed copy of `auth.json` per slot.

An account is identified by `chatgpt_account_id` + `chatgpt_user_id` from the `id_token`. Adding
an account that's already in a slot updates that slot.

**Add.**

- ChatGPT: run `codex login` with `CODEX_HOME` set to a temporary staging home that forces the
  file store. Read the `auth.json` it writes, seal it into the slot, and delete the staging home.
  The user's live sign-in is never touched while adding. Afterwards, when Codex has no sign-in
  (or the account is the active one, signed in again), the new account is switched in, so
  `codex` in a terminal uses it; an existing sign-in still waits for `switch`.
- API key: write `{"OPENAI_API_KEY": …}`; nothing to refresh.

**Live backend.** Resolve the store as Codex does: the managed `requirements.toml` (`/etc/codex/` or
`%ProgramData%\OpenAI\Codex\`), then `config.toml` in `CODEX_HOME`, then the system
`config.toml` beside `requirements.toml`, default `file`; for `keyring`/`auto`, the backend is
Secrets when `[features] secret_auth_storage` is on (default on Windows), else Direct.

- `file`: the live sign-in is `auth.json`, replaced atomically (temp file + rename, mode 0600),
  taking `auth.lock` as Codex does.
- `keyring`/`auto` + Direct: the generic password `Codex Auth` / `cli|<hash>` (`keychain.rs` on
  macOS, Credential Manager on Windows, Secret Service on Linux). Delete `auth.json` afterwards, as
  Codex does.
- `keyring`/`auto` + Secrets: read the passphrase from `codex` / `secrets|<hash>`, decrypt
  `secrets/codex_auth.age` with the `age` crate, replace `global/CODEX_AUTH`, re-encrypt with the
  same passphrase, write atomically. If the passphrase entry is missing, create one as Codex does.
- `ephemeral`: switching is refused with a message; nothing is stored to swap.

**Switch** (under the Codex lock in `locking.rs`):

1. **Capture.** Read the live sign-in. If its identity matches the current active slot, seal it
   back into that slot; it may carry rotated tokens.
2. Install the target slot's sign-in into the live backend, set `active`, and write a switch-log
   entry `{at, slot}` (used by history and repair).
3. If a `codex` process is running (`running.rs`, extended with Codex process names, the VS Code
   extension's `codex app-server` and the Codex app), warn:

   > Codex sessions already running stay on <old account> until restarted.

4. **Background server** (Codex 0.174+, `helper.rs`). Terminal sessions read their sign-in from a
   shared `codex app-server` (`$CODEX_HOME/app-server-daemon/daemon.pid`), which reads `auth.json`
   only when it starts. When it started before the last switch, HaryX runs
   `codex app-server daemon restart`, unless a session on it is running (the CLI or the Codex app;
   not an editor's own `codex app-server`, not a `--no-daemon` session): then the switch says so,
   the apps ask, and the next `list` or background pass restarts it once they end. HaryX's own
   sessions (`run`, `handoff`) start with `--no-daemon` when Codex has it. Auto-switch also runs in
   the wake agent's minute, every 5 minutes.

**Repair.** Running sessions can write the old account's refreshed tokens back. On every `list`,
poll tick and switch, HaryX compares the live sign-in's identity with the active slot:

- **Another known slot:** seal these tokens into that slot, because they are its newest refresh
  token and the slot's copy has just been revoked. Then reinstall the active slot's sign-in and
  notify:

  > A running Codex session signed back in as <B>; HaryX switched it back to <A>. Restart that
  > session to use <A>.

- **Unknown identity:** offer to add it as a new slot. Never overwrite it.

The apps watch the live file (FSEvents on macOS, ReadDirectoryChangesW on Windows), so repair
runs within seconds and not only at the next poll.

**Refresh** of inactive slots (needed for the usage API and auto-switch):

- POST the refresh to `auth.openai.com` with Codex's client ID (pinned in one constant, checked by
  task 0). Seal the rotated tokens **before** using the access token.
- Never refresh the active slot: Codex owns its live tokens, and HaryX captures them instead.
- `invalid_grant` or reuse marks the slot `signedIn: false`, with a "Sign in again" action that
  runs `add --again <num>`: the add flow, saved into the same slot.

**Limits.**

- **Active account:** take the newest `token_count.rate_limits` from rollouts written since the
  last switch-log entry (`source: "log"`). Fall back to the API.
- **Inactive accounts:** call `wham/usage` with each slot's access token, within its
  `poll_policy` budget and behind the shared schedule (Sync). Parsing is lenient: an unknown shape
  hides the bars and logs once, and never fails `list`.
- **Alerts and forecast:** run on these readings through the existing `NotificationRules`
  (macOS) and `rules.rs` (Windows), keyed `codex:<identity>`.
- **The widget:** shows the active Codex account when no Claude account is active.

**History.** Parse rollouts incrementally: an index keyed by path, size and mtime, as
`usage_history/index.rs` does. Attribute each session to the slot whose `chatgpt_account_id` and
user id match its `session_meta.creator_*`; API-key sessions use the switch log. Rollouts from before HaryX knew of Codex show "Unknown account". Cost uses
OpenAI API prices per model and token kind, and is labelled as an estimate (plans aren't billed
per token).

**Auto-switch.** Reuse `autoswitch/` with a Codex policy. When the active account's 5-hour or
weekly reading crosses the threshold, and another `signedIn` ChatGPT slot has more left, switch to
it.

- API-key slots join only if the user enables "use API keys as overflow" (off by default: they
  cost money).
- Running sessions are not interrupted. The warning and notification say that new sessions use the
  new account.

**Handoff.**

1. `handoff <session-id> <num>` switches to that account.
2. It then execs `codex resume <session-id>`.
3. The apps' Codex tab lists recent sessions (`sessions --json`), each with a "Continue on
   another account" action; sessions that have hit their limit are highlighted. They're detected
   from a `rate_limits` reading at 100% in the session's rollout.

**Sync (everything, including ChatGPT tokens).**

- Slots travel in the existing end-to-end encrypted sync (`sync/providers.rs`, `sync/crypto.rs`),
  as Claude setup tokens do.
- **One refresher per account.** A refresh revokes every other copy, so all of a user's machines
  share one refresh lease per account. It extends the `usage_share` server lease (`claimUntil`,
  `claimBy`, CAS on the row's version):
  - only the machine holding the lease refreshes;
  - it publishes the rotated sealed sign-in with `rev + 1`;
  - other machines take the newer `rev` and never refresh by themselves.
- **Captured tokens.** When a machine captures rotated tokens from its live Codex (step 1 of a
  switch, or a repair), it publishes them with `rev + 1`. Newer `rev` wins; the same `rev` breaks
  the tie by `last_refresh`.
- **Live sign-ins on other machines.** When a machine receives a newer `rev` for its active slot,
  it installs it into its live backend if no `codex` process is running. Otherwise it waits and
  installs when the last process exits.
- **Signed-out state** syncs too, so one "Sign in again" fixes every machine.
- **Known limit**, written in the user guide: two machines both running Codex on the **same**
  account at once each refresh on their own, so one of them is signed out within about 8 days.
  HaryX detects this (`invalid_grant` after a captured rotation), shows "<account> was signed out
  because it was used on two computers at once", and offers "Sign in again".
- **API keys** sync as sealed secrets with no lease.

**Team share.** Not in this release (see Out of scope).

## Tasks

Model tags follow the Model Selection Strategy; `[gate]` marks a go/no-go point.

0. `[independent][opus][gate]` **Spike: the owner, a Codex account (two for (d)), this Mac and the
   Windows PC.**
   - (a) Confirm the source facts above on a real install: the store in use, the keyring entry
     (macOS Direct; Windows Secrets) and the `auth.json` shape.
   - (b) Swap `auth.json` between two staged homes and check that plain `codex`, the VS Code
     extension and the Codex app follow, and when (on start only, or also after an app restart).
   - (c) Do the same with the keyring backend.
   - (d) Call `wham/usage` with each account's access token, and refresh one through
     `auth.openai.com`. Confirm the old refresh token is then rejected and the new one works.
   - (e) Check that `token_count.rate_limits` appears in rollouts for the current Codex version.

   **Outcome rules:**
   - If (b) fails for the app or the extension, the switch covers the CLI only, and both
     `CHANGELOG.md` and the cards say so.
   - If (d)'s usage call fails, limits for inactive accounts come from logs only, marked stale.
   - If refresh can't be done outside Codex, inactive slots refresh only when activated; sync
     still carries captured rotations.
1. `[depends: 0][sonnet]` Contract fixtures and pinning tests. Verify: `cargo test`.
2. `[depends: 1][sonnet]` `Provider::Codex`, the `--provider codex` parser and dispatch, and the
   "not available for Codex" exits. Verify: `cargo test -p haryx cli::`.
3. `[depends: 2][opus]` `codex/store.rs` + `auth.rs`:
   - slots, identity from the `id_token`, add (staging-home `codex login`), add-key, list, alias,
     remove;
   - tests drive a fake `codex` written with `write_exec`.
4. `[depends: 3][opus]` `codex/live.rs` + `switch.rs`:
   - file, keyring and `auto` backends on macOS, Linux and Windows;
   - capture, install, switch log, running warning, repair;
   - tests for each repair case and for a rotation captured on switch.
5. `[depends: 3][opus]` `codex/refresh.rs` + `limits.rs`: the refresh with sealed-first write,
   `wham/usage` with lenient parsing, log readings, poll budgets. Tests use a fake server
   (`tiny_http`, as in `tests/common`).
6. `[depends: 3][sonnet]` `codex/history.rs`: incremental rollout index, switch-log attribution,
   OpenAI prices, `usage --json`.
7. `[depends: 4,5][opus]` Auto-switch Codex policy, wake if it applies (task 0 decides whether a
   wake ping makes sense for Codex windows), handoff + `run`.
8. `[depends: 4,5][opus]` Sync:
   - sealed slots;
   - the `rev` rule;
   - the refresh lease on the HaryX API (`usage_share` rows gain `kind: "codex-refresh"`), plus a
     migration and a deploy;
   - tests with two simulated machines, covering the lease, a captured rotation and the
     signed-out spread.
   - **Built (2026-12-08), with one change to the plan:** the lease is not a `usage_share` row
     and needs no server change, migration or deploy. Each slot is a `provider-credential` row
     (provider `codex`, end-to-end encrypted, the sign-in merged as a digest) whose body also
     carries `rev`, `lastRefresh`, `signedIn` and, for ChatGPT slots, `leaseBy`/`leaseUntil`
     (6 h, renewed at half). The row's version CAS settles two machines claiming at once.
     `sync/codex.rs` (merge rules), `provider/codex/lease.rs` (refresh gate),
     `switch::sync_live` (capture / install into the live Codex), tests in
     `sync/tests_codex.rs`. Install waits while `codex` runs and happens at the next sync after
     it exits (not on process exit itself).
9. `[depends: 1-7][sonnet]` macOS app:
   - Codex tab and cards, menu bar section, alerts in `NotificationRules`;
   - repair notifications and the live-file watcher;
   - the usage history view, and the widget fallback.
10. `[depends: 1-7][sonnet]` Windows app: the same on the Codex tab, the flyout, `rules.rs`, a
    `ReadDirectoryChangesW` watcher, and the history view.
11. `[depends: 8][sonnet]` HaryX web: Codex accounts in the account list (metadata only).
12. `[depends: 1-11][haiku]` Docs:
    - `docs/user-guide.md` and its Vietnamese copy, README,
      `docs/roadmap.md`, `CHANGELOG.md`;
    - the landing page feature list (`apps/landing`).
13. `[depends: all][opus]` Hand test on both machines (the checklist in Per surface), then
    release.

## Per surface

| Surface | Change | Checks |
|---|---|---|
| CLI | `provider/codex/*`, parser, sync, refresh lease client | `cargo fmt --check`, `cargo clippy`, `cargo test`; hand test: add 2, switch, repair, auto-switch, handoff |
| macOS app | Codex tab, menu bar section, alerts, watcher, history, widget | `swift build`, `swift test`; hand test with the Codex app open during a switch |
| Windows app | Codex tab, flyout, `rules.rs`, watcher, history | `npm run check`, `npm test`, `cargo test` in `src-tauri`; hand test on the PC with Credential Manager |
| HaryX API | `codex-refresh` lease kind + migration | API tests; deployed before the apps ship |

## Risks

- **Undocumented interfaces.** `wham/usage`, the refresh client ID, the keyring entry names and
  the Secrets file format were read from the Codex source (7d6f047) and can change with any Codex
  update. Each sits behind one constant or parser, and failures degrade to
  log-only readings or "Sign in again". Nothing crashes. `doctor` reports the Codex version and
  which features work with it.
- **Revoked tokens from sync.** The lease prevents HaryX's own refreshes from colliding. It cannot
  stop two running Codex processes on two machines refreshing the same account. Detected and
  explained, as described in Sync.
- **Running sessions put the old account back.** Repair fixes the live sign-in within seconds
  when an app is running, and at the next CLI command when it isn't.
- **Silent `auto` fallback.** Writing both stores on a switch keeps them in step. `doctor` warns
  when they differ.
- **Tokens in logs.** Access and refresh tokens are never printed, logged or put in JSON;
  `keyHint` is the last 4 characters only. The security review covers `codex/*` before merging.

## Out of scope (first release)

- Team share of Codex accounts, and setup profiles.
- Per-skill or per-MCP breakdown of Codex usage.
- Codex Cloud tasks (chatgpt.com/codex) and their limits beyond what `wham/usage` returns.
- Azure OpenAI and other `model_provider` setups in `config.toml`.
- Running two Codex accounts side by side (per-run `CODEX_HOME` profiles), which the owner turned
  down in favour of switching. Could be added later for `haryx run`.
