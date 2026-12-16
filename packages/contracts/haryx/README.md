# haryx JSON fixtures

Payloads captured from the Rust `haryx` CLI (`cli/`), checked by the macOS app tests so the app
keeps decoding haryx output as well as cswap's (`../cswap`).

- `list-unavailable.json` — `haryx list --json` in a sandbox with two accounts and the usage
  endpoint unreachable (`usage: null`, `usageError`, `usageRetryAt`).
- `gemini-list.json` — `haryx ai --provider gemini list --json`: Gemini CLI accounts (`credential`
  `api_key` or `vertex`, `keyHint`, `vertex {project, location}`, `active` for the default).
- `antigravity-list.json` — `haryx ai --provider antigravity list --json`: the same envelope, with
  `credential: "google"`, `email` (from agy's own log, `null` until signed in), `signedIn` (the
  profile has a sign-in; HaryX never reads it) and `profile` (the agy profile folder); top-level
  `autoSwitch` (absent from older CLIs: off).
- `accounts-codex.json` — `haryx ai --provider codex list --json`: Codex CLI accounts, the same envelope
  with `credential` `chatgpt` or `api_key`, `email`, `plan` (`plus`, `pro`, `business`, … or `null`),
  `keyHint` (API keys only, last 4 characters), `signedIn` (false after a refresh was refused for good)
  and `usage` (`null` for API keys and while nothing was read): `fiveHour` and `sevenDay`, each
  `utilization`, `resetsAt`, `source` (`api` for `wham/usage`, `log` for Codex's own session logs),
  `readAt` and the forecast fields `expectedPct`, `projectedExhaustionAt`, `willLastToReset`. No token
  is ever in it.
- `accounts-grok.json`, `accounts-copilot.json`, `accounts-zed.json`, `accounts-kiro.json` —
  `haryx ai --provider grok|copilot|zed|kiro list --json`: `provider`, `active`, and per account
  `num`, `alias`, `active`, `credential` (`oauth` or `api_key`), `email` (GitHub login for Copilot,
  user id for Zed, the account's email for Kiro), `plan`,
  `keyHint`, `signedIn`, `follows`, `usage` (`{windows: [{kind: day|week|month|period,
  utilization, resetsAt, source, readAt, expectedPct, projectedExhaustionAt, willLastToReset}]}` or
  `null`) and `usageError`. Grok, Copilot and Kiro add `autoSwitch` (bool) and `threshold`
  (percent) to the envelope, as `haryx ai --provider grok|copilot|kiro auto [on|off] [--threshold N]
  --json` prints
  them (`{schemaVersion, provider, autoSwitch, threshold}`); Zed has neither. An automatic switch
  that `list` made is said on stderr.
- `accounts-all.json` — `haryx ai accounts --json`: every provider's accounts in one shape, built
  from the provider fixtures here (`cswap/list.json` with an alias, `antigravity-list.json` plus
  `antigravity-usage.json`, `accounts-codex.json`, and Gemini failing to read). `providers`: `id`,
  `name`, `active`, `autoSwitch` (`{on, threshold}` or `null`), `supports` (`switch`, `sessions`,
  `autoSwitch`, `wake`, `mappings`, `profiles`), `error` (`{message}` when that provider could not
  be read; its accounts are then absent) and `extras` (its list envelope without the accounts).
  `accounts`: `id` (`provider:num`), `provider`, `num`, `alias`, `email`, `label` (alias, email,
  `Key …hint` or `Account N`), `plan`, `credential`, `keyHint`, `active`, `signedIn`, `disabled`,
  `windows` (each `kind` `fiveHour`/`sevenDay`/`other`, `label`, used `pct`, `resetsAt`,
  `expectedPct`, `projectedExhaustionAt`, `willLastToReset`, `readAt`, `stale`; Antigravity adds
  `group`), `usageError` and `extras` (the provider's own account object). Regenerate with
  `UPDATE_CONTRACTS=1 cargo test -p haryx-core feed`.
- `usage-report-codex.json` — `haryx ai --provider codex usage --json`: `usage-report.json`'s shape plus
  `cachedInput` (= `cacheRead`) and `reasoning` (already inside `output`) per row and in `total`, and
  top-level `provider: "codex"` and `estimate: true` (OpenAI API prices; ChatGPT plans are not billed per
  token).
- `sessions-codex.json` — `haryx ai --provider codex sessions --json`: recent Codex sessions from its
  rollouts, newest first (`--limit`, default 20). Each: `id`, `startedAt`, `updatedAt`, `cwd` and
  `project` (its last folder; both `null` when unknown), `account` (`{num, alias, email}`, attributed
  as `usage` attributes sessions, or `null` when unknown), `approximate` (attributed from the switch
  log), `model` (the last one used), `limits` (the newest `rate_limits` the session saw, in
  `accounts-codex.json`'s `usage` shape plus `plan`, or `null`) and `limitReached` (either window at
  100%: the apps offer "Continue on another account", which runs `handoff <id> <num>`).
- `antigravity-usage.json` — `haryx ai --provider antigravity usage --json`: per account, `quota`
  (`group`, `window` `weekly`|`5h`, `remainingFraction` 0..1, `resetTime` or `null`) or `error`;
  top-level `next`, the account with the most quota left (what a `run` without an account starts as
  with auto-switch on), or `null`.
- `profile-list.json` — `haryx ai profile list --json`: saved profiles (the live `default` is implicit).
- `profile-show.json` — `haryx ai profile show --json`: inventory items with `category`, `id`, `kind`
  (`file`, `folder`, `key`, `mcp`, `plugin`, `accounts`), `size`, `files`, `status` (`ok`, `broken`,
  `secret`, `needs-secret`) and `detail`.
- `profile-plan.json` — `haryx ai profile apply NAME --dry-run --json`: one entry per item with `action`
  (`add`, `update`, `merge`, `remove`, `same`, `skip`), plus `runs_code`, `missing_requires`, `warnings`.
- `profile-diff.json` — `haryx ai profile diff NAME --json`: `state` per item (`only-left`, `only-right`,
  `differs`, `same`).
- `wake-status.json` — `haryx ai wake status --json` (synthetic accounts): settings (`accounts` opted in by
  number, `quietHours`, `weeklyCapPct`), `agentInstalled`, one row per account (`on`, `lastWakeAt`,
  `lastCheckAt`, `nextDue`, `lastResult`: `woke`, `not-due`, `skip:<reason>`, `failed:<kind>`) and the last
  `events`.
- `sessions.json` — `haryx ai sessions --json` (synthetic): every live Claude Code session with `pid`,
  `account` (slot number, `null` when a default-profile session has no active account), `email`, `profile`
  (`default` for `~/.claude`, `session` for a slot's own profile), `sessionId`, `cwd`, `startedAt` (epoch ms),
  `kind`, `entrypoint`, `status` (`busy`, `idle`, `waiting` or `null`), plus `unreadable` (records that
  could not be read). Read from Claude Code's `sessions/{pid}.json` records, so it works on every OS; the
  Windows app uses it in place of the macOS app's native process scan.

- `whoami.json`, `consents.json`, `machines.json`, `usage-sync.json` — the HaryX account contracts, camelCase;
  field rules are in `../README.md`. `consents.json` and `machines.json` are also the response bodies of
  `GET /api/v1/consents` and `GET /api/v1/machines`.
- `team-list.json`, `team-show.json` — `haryx team list --json` and `haryx team show --json`; the
  contract is in `docs/team-share-plan.md` (Contract). `invites` in `team-show.json` and `shares` are
  present for admins only (empty for members).
- `brain-status.json` — `haryx brain status --json`; the contract is in `docs/second-brain-plan.md`.
- `brain-auth-list.json` — `haryx brain auth --list --json`: each GitHub sign-in (`way`: `wecoap`,
  `gh`, `token`, always in that order), whether it gives a token on this machine (`available`), the
  GitHub account it signs in as (`login`, `null` when not available or GitHub turned it down) and why
  not (`error`). `chosen` is the way picked with `haryx brain auth --use`, or `auto`.
- `brain-repos.json` — `haryx brain repos --json`: the private repositories (`name` is `owner/name`,
  `url` the https clone URL) the sign-in git uses (`auth`) can reach, most recently updated first.
