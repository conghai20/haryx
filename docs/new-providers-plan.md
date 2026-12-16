# Six more providers — plan

Status: **wave 1 built** (2026-12-15) from the no-account spike plus clean-room facts taken from
cockpit-tools (owner's decision, below). The hand test with two real accounts per tool is still
owed before a release (hand test pending). Docs, changelog and landing updated. **Wave 2: Kiro
built** (2026-12-16) on the CLI, macOS and Windows from a no-account spike of Kiro 1.7.43 and
kiro-cli 3.11.0 (owner's decision: code from the known facts); hand test with two real Kiro accounts
pending. **Cursor meets its stop condition** and is dropped, as Windsurf is (see "Wave 2 spike").

HaryX manages Claude, Gemini, Antigravity and Codex accounts. This plan adds six more coding tools,
in two waves:

- **Wave 1**: Grok Build (`grok`), GitHub Copilot CLI (`copilot`) and Zed.
- **Wave 2**: Cursor, Windsurf (now Devin Desktop) and Kiro.

Each wave ships on the CLI, the macOS app and the Windows app together (`CLAUDE.md`).

Owner's decisions (2026-12-11):

| Question | Decision |
|---|---|
| Which providers | **Strong + medium** from the cockpit-tools survey: Cursor, Windsurf, Kiro, GitHub Copilot, Grok CLI, Zed. The China-market tools (CodeBuddy, Qoder, Trae, WorkBuddy, ZCode), the Codex/Claude front-ends (T3 Code, Orca) and MiniMax Code are out |
| How they ship | **Two waves**: Grok, Copilot, Zed first; Cursor, Windsurf, Kiro second |
| Switching while an editor app is open | **Quit, switch, reopen**: HaryX asks first, quits the app, swaps the sign-in, reopens it |
| First-release extras | **Usage alerts, auto-switch and sync across machines**, on top of accounts, switching and usage bars |
| Undocumented usage endpoints | **All except Zed**: Zed shows its plan and sign-in only, never polled (plan dropped on 2026-12-14, below) |

Owner's decisions after the review (2026-12-14):

| Question | Decision |
|---|---|
| Syncing Copilot sign-ins (GitHub `gho_` tokens, no expiry, may reach repos) | **Sync like the other static tokens**, no separate opt-in. The risk is accepted and written under Risks |
| Zed's non-public `users/me` endpoint | **Never called.** HaryX makes no Zed network calls; an account is named by its Zed user id and alias, with no plan shown |
| Auto-switch for Copilot | **Same as the other providers** |
| macOS desktop widget | **Shows the new providers that have usage windows** (all but Zed) |

## How this was researched

cockpit-tools (jlcodes99) was used **only as a list of tools worth supporting**. Its licence is
CC BY-NC-SA 4.0 (non-commercial, share-alike), so none of its code or reading of its code goes into
HaryX. The facts below come from each tool's own docs, its own open source where there is some, and
the shape of files on this Mac (never their secret values):

| Tool | Sources |
|---|---|
| Grok Build | `xai-org/grok-build` (Apache-2.0) at 2bdd1d6; docs.x.ai/build |
| Copilot CLI | docs.github.com (copilot-cli auth, config dir reference); VS Code's bundled extension |
| Zed | `zed-industries/zed` at 7195139 (read for facts only, GPL); zed.dev/terms |
| Cursor | the installed `cursor-agent` 2026.01.23 bundle; community write-ups |
| Windsurf / Devin | docs.devin.ai (desktop FAQ, quota); community usage trackers |
| Kiro | kiro.dev docs; `~/.aws/sso/cache` on this Mac; community gateways (AGPL, facts only) |

Every fact marked *(spike)* below is unconfirmed and is settled by that wave's task 0 before any
code depends on it.

## Wave 1 spike (task 0) — results so far

Run 2026-12-14 on the Mac only, with **no accounts** (the owner has none yet). Installed: Grok
1.0.112 (official installer, `~/.grok/bin`), Copilot CLI 1.0.125 (`npm i -g @github/copilot`), Zed
1.32.0 (Homebrew cask). Settled from Grok's Apache-2.0 source (`xai-org/grok-build` at 2bdd1d6,
`SOURCE_REV` 559751f), Copilot's own `--help` and `copilot help <topic>` text, and xAI's site.
Copilot's binary is proprietary and was not read.

**Settled:**
- **Grok rotates refresh tokens.** `xai-grok-login/src/manager.rs` handles a "sibling process rotated
  the RT" race, and a spent refresh token is rejected (`RefreshTokenRejected`). So a parked copy
  goes stale once a live session refreshes: capture back and the shared lease are required for Grok
  OAuth in wave 1. Refresh runs under an exclusive `flock` on `auth.json.lock` (crate `fs2`), held
  across the identity-provider call; HaryX must take the same lock before any read or write of
  `auth.json`.
- **Grok billing headers** (`xai-grok-shell/src/extensions/billing.rs`):
  `GET <proxy>/billing?format=credits`, proxy default `https://cli-chat-proxy.grok.com/v1`
  (`GROK_PROXY_URL` overrides), with `Authorization: Bearer <key>`,
  `X-XAI-Token-Auth: xai-grok-cli`, `x-userid: <user_id>`, `x-grok-client-version`. A deployment
  (enterprise) key sends a bare bearer without `X-XAI-Token-Auth`.
- **Copilot can take a token through its own command.** `copilot login --with-token` reads a token on
  standard input and saves it to the system credential store (plain text in
  `$COPILOT_HOME/config.json` only when no store works, or when `storeTokenPlaintext` is set). This
  is the preferred way to install a sign-in, ahead of writing the `copilot-cli` keychain item.
  Accepted tokens: OAuth tokens from the Copilot CLI app or from `gh`, and fine-grained PATs with
  "Copilot Requests"; classic `ghp_` PATs are refused.
- **Copilot's `/user` switch is interactive only** (a slash command inside a session); there is no
  `copilot user switch` command.
- **Copilot's `/logout` deletes the saved token** (keychain, or `config.json` under the active
  Copilot home) and does not revoke it, as the plan assumed. Environment tokens and `gh` logins are
  untouched by it. `XDG_*` variables no longer move Copilot's files; only `COPILOT_HOME` does.
- **xAI terms:** the live consumer terms page still returns 403 to automated fetches. Earlier
  consumer versions (from 2025-01-02) forbid sharing account credentials or making an account
  available to anyone else; the explicit "circumvent account limits" and "one login among several
  users" bans found are in the enterprise terms.

**Still open, needs two accounts per tool (the gate stays closed):**
- Grok: `GROK_HOME=<staging> grok login` leaving the live file alone; a running `grok` picking up a
  swapped `auth.json`; refresh-token lifetime.
- Copilot: whether `copilot login --with-token` makes that account the active one (or only adds it);
  the keychain account name; where the account list and last-used user are kept; whether
  `COPILOT_HOME` separates the keychain entry; the `copilot_internal/user` request headers.
- Zed: the exact keychain and Credential Manager items, a swap plus restart, and whether a token
  still works after that account signs out elsewhere.
- The owner reads the live xAI consumer terms in a browser.
- Everything on the Windows PC.

## Wave 2 spike (task 12) — results (2026-12-16)

Read from the installed apps' own bundles and files on this Mac, without a real account (owner's
decision). Nothing here has been confirmed against a second account yet.

**Cursor — stop condition met, dropped.** Cursor 3.35 is now sold as "Grok Build Desktop"
(Homebrew cask `grok-build-app`, `/Applications/Grok Build.app`), but inside it is still Cursor
(bundle id `com.todesktop.230313mzl4w4u92`, `cursorAuth/*` keys, `api2.cursor.sh`).
- Every session is bound to a device key (DPoP): `cursorAuth/dpopJkt` names the key, and the main
  process keeps it as a hardware P-256 key (Secure Enclave, TPM). On each sign-in `activateKey`
  deletes the previous key, so a parked account's tokens stop working as soon as another account
  signs in. Restoring the `ItemTable` values does not bring the key back.
- The xAI sign-in is kept encrypted (`secret://cursorAuth/xaiBrowserSession`).
- `cursor-agent` 2026.12.15 (cask `cursor-cli`) uses the same `hardware-p256` DPoP, behind the
  server flag `cli_dpop_login` (env `CURSOR_CLI_DPOP_LOGIN`), and also clears the old key on login.
- What would still work: one Cursor profile per account (`--user-data-dir`), each signed in once.
  The owner put per-profile launching out of scope for this plan.

**Kiro — built.** Kiro 1.7.43 (`dev.kiro.desktop`) and kiro-cli 3.11.0:
- IDE: `~/.aws/sso/cache/kiro-auth-token.json` (`accessToken` and `refreshToken` are opaque,
  `expiresAt`, `authMethod` `social` | `IdC`, `provider`, `profileArn`; IdC adds `clientIdHash` and
  `region`), `kiro-connection.json` (IdC: `provider` BuilderId / Internal / Enterprise, `startUrl`,
  `region`) and the client registration `<clientIdHash>.json` (`clientId`, `clientSecret`). Builds
  under another app name add a suffix (`kiro-auth-token-<slug>.json`); HaryX handles Kiro's own.
- Refresh: social `POST https://prod.us-east-1.auth.desktop.kiro.dev/refreshToken` `{refreshToken}`;
  IdC SSO-OIDC `CreateToken` at `https://oidc.{region}.amazonaws.com/token` with the client
  registration. Refresh tokens rotate.
- Usage and who: `GET https://q.{region}.amazonaws.com/getUsageLimits?profileArn=…&origin=AI_EDITOR&resourceType=AGENTIC_REQUEST&isEmailRequired=true`
  with the bearer token (no `TokenType` header for these sign-ins); regions `us-east-1`,
  `eu-central-1`. It returns `userInfo` (`email`, `userId`), `subscriptionInfo.subscriptionTitle`,
  `usageBreakdownList[]` (current and limit, free trial) and `nextDateReset`. The tokens carry no
  identity and no email is stored locally, so who an account is needs this call.
- kiro-cli: `data.sqlite3` (macOS `~/Library/Application Support/kiro-cli`, Linux
  `~/.local/share/kiro-cli`, Windows `%LOCALAPPDATA%\kiro-cli`: upstream Amazon Q CLI, which kiro-cli
  renames, puts its database under `dirs::data_local_dir()`; not yet seen on a Windows machine), table
  `auth_kv`, keys `kirocli:social:token`, `kirocli:odic:token`, `kirocli:odic:device-registration`,
  `kirocli:external-idp:token`. The social value is `{access_token, refresh_token, expires_at,
  provider, profile_arn}`. kiro-cli's own bookkeeping keys are left alone.
- `KIRO_API_KEY` in the environment overrides the IDE's sign-in: `doctor` warns.
- DPoP appears only in the bundled `aws login` provider (a software key in its file), not in Kiro's
  own sign-in, so a parked Kiro account can be put back.
- The Kiro and AWS terms were not read (not found, as in the research).

How it was built: one Kiro account is the IDE's files and kiro-cli's rows together
(`live/sqlite_rows.rs`, one `BEGIN IMMEDIATE` transaction; `rusqlite`, bundled). A switch needs Kiro
closed (`--reopen` quits and reopens it). Only at a switch or an add (never on a plain read: the
apps poll), with Kiro closed and its live token expired, HaryX refreshes it and writes it back
under its lock before capture-back, so it can still tell whose it is; if Kiro wrote its own sign-in
meanwhile, Kiro's wins. A client registration is written only when it is one, never over another
tool's file in `~/.aws/sso/cache`, and no copy of its secret is kept. Auto-switch never quits an open Kiro: it says once which account it would move to and switches
on the next pass after Kiro closes. No `vscdb.rs` or `toml.rs`: they were for Cursor and Windsurf.

## Clean-room facts from cockpit-tools (2026-12-15)

The owner chose, on 2026-12-15, to read cockpit-tools (commit 4f83493, CC BY-NC-SA 4.0) **for facts
only**: where each tool keeps its sign-in, item names, endpoints and field names. None of its code,
structure or algorithms goes into HaryX (MIT), and the people who wrote HaryX's adapters did not read
it; they worked from this section. "Confirmed" means a second source agrees (the tool's own source or
docs, or this Mac).

**Grok**
- Confirmed: client id `b1a00492-073a-47ea-816f-4c329264a828` (grok-build `xai-grok-login/src/config.rs`);
  the OAuth entry key is `https://auth.x.ai::<client_id>`.
- Entry fields: `key`, `auth_mode`, `user_id`, `email`, `first_name`, `last_name`, `team_id`,
  `principal_id`, `principal_type`, `refresh_token`, `expires_at`, and `oidc { oidc_issuer,
  oidc_client_id }`. A switch replaces that one entry and keeps every other entry in the file.
- Token endpoint `https://auth.x.ai/oauth2/token`, form body `grant_type=refresh_token`, `client_id`,
  `refresh_token`. `invalid_grant` or 401 means the refresh token was spent (rotated elsewhere).
- Billing request headers: `Authorization: Bearer <key>`, `X-XAI-Token-Auth: xai-grok-cli`,
  `x-grok-client-version` (HaryX sends the installed `grok --version`), `x-userid`. Unified-billing
  accounts (`config.isUnifiedBillingUser`) report from `sharedPool` / `weeklyCredits` /
  `subscriptionCredits` / `includedCredits` instead of the top-level fields.
- cockpit takes its own lock, not Grok's `auth.json.lock` flock, so it can race a refreshing `grok`.
  HaryX keeps this plan's rule: take Grok's flock.

**Copilot CLI**
- cockpit only covers Copilot inside VS Code, so it adds nothing for the CLI.
- Confirmed (docs.github.com): token in the keychain under service `copilot-cli`, plaintext in
  `config.json` only without a keychain; `config.json` keeps `loggedInUsers`; `COPILOT_HOME` moves
  the whole folder.
- `copilot_internal/user`: `Authorization: token <gh token>`, `Accept: application/json`,
  `X-GitHub-Api-Version: 2025-04-01`; reads `copilot_plan`, `quota_snapshots.premium_interactions`
  (`entitlement`, `remaining`, `percent_remaining`, `unlimited`), `quota_reset_date`, and the free
  tier's `limited_user_quotas` / `limited_user_reset_date`.
- Decision: since the keychain account name is unknown, HaryX finds the live `copilot-cli` item by
  service and keeps whatever account name it has, rather than writing a guessed one.

**Zed**
- Confirmed (zed `crates/client/src/client.rs`): macOS internet password, server `https://zed.dev`,
  account = numeric user id, password = access token. Windows: generic credential, target
  `zed:url=https://zed.dev`. cockpit restarts Zed after a swap.

**Cursor** (wave 2)
- Confirmed on this Mac (Cursor 3.12.30): `ItemTable` keys `cursorAuth/accessToken`,
  `cursorAuth/refreshToken`, `cursorAuth/cachedEmail`, `cursorAuth/cachedSignUpType`,
  `cursorAuth/stripeMembershipType` are plain text today. A "Cursor Safe Storage" keychain item
  exists, so a move to encrypted storage is possible.
- Refresh: JSON POST `https://api2.cursor.sh/oauth/token`; the response may or may not carry a new
  refresh token. Usage: `GET https://cursor.com/api/usage-summary` with the session cookie.
  `cursor-agent` storage: still unknown.

**Windsurf / Devin** (wave 2) — **stop condition met**
- The sign-in is also kept in safeStorage-encrypted `secret://` entries (keychain "Devin Safe
  Storage" / DPAPI), and the `apiKey` is re-issued and bound to the machine on every switch, from a
  long-lived `auth1` token. A parked `apiKey` cannot be swapped back in. Windsurf is dropped from
  wave 2 unless a later spike finds the plain `windsurfAuthStatus` value is enough.

**Kiro** (wave 2)
- IDE file `~/.aws/sso/cache/kiro-auth-token.json`; Builder ID / Identity Center also need
  `~/.aws/sso/cache/<clientIdHash>.json` (`clientId`, `clientSecret`, `scopes`).
- Refresh: social `POST https://prod.us-east-1.auth.desktop.kiro.dev/refreshToken`; Builder ID / IdC
  `POST https://oidc.{region}.amazonaws.com/token`. Refresh tokens rotate (lease mandatory, as planned).
- Usage: `GET https://management.{region}.kiro.dev/Get-Usage-Limits?origin=AI_EDITOR&profileArn=…`
  (`TokenType` header for IdC), fields `usageBreakdownList[]`, `nextDateReset`,
  `subscriptionInfo.subscriptionTitle`. kiro-cli's `auth_kv`: still unknown.

## What each tool does with its sign-in

### Wave 1

**Grok Build** (`grok`, all three OSes, one binary):
- Sign-in: `$GROK_HOME/auth.json` (default `~/.grok/auth.json`, mode 0600, a lock file beside it).
  `GROK_HOME` moves the whole folder; `GROK_AUTH_PATH` moves only the file. No keychain.
- The file is a map keyed by scope: `"https://auth.x.ai::<client_id>"` for an OAuth sign-in,
  `"xai::api_key"` for an API key (`grok login --api-key`). Each entry has `key`, `auth_mode`,
  `user_id`, `email`, names, `team_*`, `refresh_token`, `expires_at`.
- Login: `grok login` (browser, PKCE) or `grok login --device-auth`. `GROK_HOME=<staging> grok login`
  signs in without touching the live file. `grok logout` deletes the local entry and does not revoke.
- Refresh: standard OAuth refresh against `auth.x.ai`, about 5 minutes before expiry. The identity
  provider **rotates refresh tokens** (task 0), so a parked copy can go stale once a live session
  refreshes.
- Usage: `GET https://cli-chat-proxy.grok.com/v1/billing?format=credits` with the bearer `key` and
  `x-userid`; returns `creditUsagePercent`, `monthlyLimit`, `used`, on-demand fields,
  `billingPeriodStart/End` and `subscriptionTier`. The `X-XAI-Token-Auth` header value is *(spike)*.
- A running `grok` picks up a changed `auth.json` without a restart (its docs say so).

**GitHub Copilot CLI** (`copilot`, npm `@github/copilot`):
- Sign-in lookup order: `COPILOT_GITHUB_TOKEN`, `GH_TOKEN`, `GITHUB_TOKEN`, the saved OAuth token,
  then `gh auth token`. **An environment variable silently wins** over the saved sign-in.
- Saved token: OS keychain, service `copilot-cli` (account name *(spike)*); plaintext in
  `$COPILOT_HOME/config.json` (JSONC) only when no keychain exists.
- The CLI already keeps several accounts (`/user list`, `/user switch`, `copilot login` again to add)
  and remembers the last used. *(spike)*: where it stores the list and the last-used user, and
  whether `COPILOT_HOME` also separates the keychain entry.
- **Prefer the CLI's own switch.** If the spike finds the account list and last-used user in a file
  HaryX can set (or a non-interactive switch command), HaryX switches by setting the last-used user
  and leaves the keychain entries to Copilot. Swapping the `copilot-cli` keychain item is the
  fallback, used only when that is not possible, because two programs writing the same item would
  fight over it.
- Tokens are `gho_` OAuth tokens with no refresh token; `/logout` does not revoke them.
- Usage: `GET https://api.github.com/copilot_internal/user` returns `copilot_plan`, `quota_snapshots`
  (premium interactions, chat, completions, each with entitlement and `percent_remaining`) and
  `quota_reset_date` (monthly). Request headers *(spike)*.
- Copilot inside VS Code is **not** covered: its token is encrypted with VS Code's own safe-storage
  key, and VS Code already switches GitHub accounts itself.

**Zed** (the editor):
- Sign-in: one OS credential, the same code on every OS:
  - macOS: Keychain internet password, server `https://zed.dev`, account = numeric user id,
    data = access token;
  - Windows: Credential Manager generic credential, target `zed:url=https://zed.dev`;
  - Linux: Secret Service item with attributes `url`, `username`, label `zed-github-account`.
- No refresh token and no client-side expiry; a 401 makes Zed delete the item and ask for a new
  sign-in. Sign-out clears the item and sends no revoke *(spike: does the server keep the token)*.
- Zed reads the credential at start only, so a swap needs Zed restarted.
- Identity: the credential's account (macOS), user name (Windows) or `username` attribute (Linux)
  is Zed's numeric user id. HaryX keys the slot on it and shows it with the alias the user gives.
- Zed's terms forbid "seek[ing] to access non-public APIs", so HaryX **makes no Zed network calls**:
  no `cloud.zed.dev/client/users/me`, no plan, no usage bars, no auto-switch for Zed.

### Wave 2

**Cursor** (the app, and `cursor-agent`):
- App sign-in: `state.vscdb` (SQLite, table `ItemTable`) under the Cursor user-data folder
  (`~/Library/Application Support/Cursor`, `%APPDATA%\Cursor`, `~/.config/Cursor`), keys
  `cursorAuth/accessToken`, `cursorAuth/refreshToken`, `cursorAuth/cachedEmail`,
  `cursorAuth/cachedSignUpType` and `cursorAuth/stripeMembershipType`.
- `cursor-agent` sign-in: `~/.cursor/auth.json` (`%APPDATA%\Cursor\auth.json`,
  `$XDG_CONFIG_HOME/cursor/auth.json`) with `{accessToken, refreshToken, apiKey?}`, or keychain
  items `cursor-access-token` / `cursor-refresh-token` / `cursor-api-key` *(spike)*.
- The app and the CLI keep separate sign-ins to the same backend. *(spike)*: whether one token pair
  works in both, so one Cursor account switches both.
- Tokens are JWTs for `api2.cursor.sh`; refresh endpoint, lifetimes and rotation *(spike)*.
- *(spike, stop condition)*: whether current Cursor (and Devin Desktop) still keep the sign-in as a
  plain `ItemTable` value, or have moved it into Electron `safeStorage`-encrypted secret storage as
  VS Code does. Encrypted values are out of reach, and the tool is dropped from the wave.
- Usage: the dashboard service on `api2.cursor.sh` (`GetCurrentPeriodUsage`, `GetPlanInfo`,
  `GetUsageLimitPolicyStatus`). Schemas *(spike)*.

**Windsurf → Devin Desktop**:
- Renamed on 2026-06-02. Data moved to `Devin/` user-data folders; the old `Windsurf/` folders are
  still read. HaryX looks in `Devin/` first, then `Windsurf/`.
- App sign-in: `state.vscdb`, key `windsurfAuthStatus`, JSON with `apiKey` (other fields
  *(spike)*). The `devin` CLI keeps `windsurf_api_key` in `credentials.toml`
  (`~/Library/Application Support/devin/`, `%APPDATA%\devin\`).
- The key comes from a browser sign-in exchanged through `RegisterUser`, and may be re-issued
  *(spike)*.
- Usage: `POST https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus`
  (Connect JSON) returns `planInfo.planName`, `dailyQuotaRemainingPercent`,
  `weeklyQuotaRemainingPercent`, `dailyQuotaResetAtUnix`, `weeklyQuotaResetAtUnix` and
  `overageBalanceMicros`. `hideDailyQuota` may flip the daily figure's meaning *(spike)*.

**Kiro** (the IDE, and `kiro-cli`):
- IDE sign-in: `~/.aws/sso/cache/kiro-auth-token.json` with `accessToken`, `refreshToken`,
  `profileArn`, `expiresAt`, `authMethod` (`social`, or Builder ID / Identity Center) and
  `provider`. Builder ID and Identity Center sign-ins also have a client-registration file beside it
  *(spike)*. Other files in that folder belong to the AWS CLI and are never touched.
- `kiro-cli` sign-in: its own SQLite database (`~/Library/Application Support/kiro-cli/data.sqlite3`,
  `~/.local/share/kiro-cli/data.sqlite3`), table `auth_kv`, keys `kirocli:social:token` or
  `kirocli:odic:token`. Since kiro-cli 2.16 the CLI no longer shares the IDE's file.
- Access tokens last about an hour. **Refresh tokens look single-use**: whoever refreshes first
  kills every other copy. Capture-back and the refresh lease are mandatory for Kiro.
- Usage: CodeWhisperer `GetUsageLimits` (`origin=AI_EDITOR`, `resource_type=AGENTIC_REQUEST`,
  `profileArn`), giving monthly credits used and limit and the reset date. Host and headers
  *(spike)*.

## User-facing flow

The same commands for every new provider, `<id>` being `grok`, `copilot`, `zed`, `cursor`,
`windsurf` or `kiro`:

```
haryx ai --provider <id> add                 # sign in to another account (see Add)
haryx ai --provider grok add-key             # Grok API key: prompt, or --stdin
haryx ai --provider <id> list [--json]       # slots, active mark, plan, usage windows, resets
haryx ai --provider <id> switch <num|alias> [--reopen]
haryx ai --provider <id> login <num>         # sign in again when signed out
haryx ai --provider <id> remove <num> | alias <num> <name>
```

**Adding an account.** HaryX parks the current sign-in in its slot, clears the live one, then runs
the tool's own sign-in: `grok login` / `copilot login` / `cursor-agent login` in the terminal, or
it opens the app (Zed, Cursor, Devin, Kiro) and waits for the user to sign in there. As soon as a new
sign-in appears, HaryX seals it into a slot (or updates the slot it already has) and leaves it
active. Cancelled or timed out (10 minutes), the parked sign-in is put back. HaryX never runs a
tool's sign-out, because for some tools that revokes the token it just saved.

**Switching while an editor app is open** (Zed, Cursor, Devin, Kiro). The CLI refuses with an
`appRunning` error naming the app. The apps show "Quit Cursor to switch? It reopens on
<account>." and retry with `--reopen`, which quits the app, swaps, and starts it again. In a
terminal, `--reopen` does the same without asking.

**Running CLI sessions** (Grok, Copilot): as with Codex, a switch warns that running sessions keep
their account until restarted (Grok picks up the change by itself).

**In the apps.** Each new provider is a section on Accounts, Usage and Auto-switch, a row in the menu
bar panel and the tray flyout, and a switch in Preferences › Providers, all from the shared feed. Its
cards show the plan and its usage windows: Grok monthly credits, Copilot monthly premium requests,
Windsurf daily and weekly quota, Cursor the current period, Kiro monthly credits, Zed the user id
and alias only. The macOS desktop widget shows the new providers that have usage windows (all but
Zed), as it shows the existing ones.

## The contract (written once, before any surface)

Additive: `schemaVersion` stays 1, and nothing the existing providers print changes.

- `haryx ai --provider <id> list --json`, in the shared envelope. Each account has:
  - `num`, `alias`, `active`, `provider`;
  - `credential`: `"oauth"` or `"api_key"`;
  - `email` (the GitHub login for Copilot, the numeric user id for Zed), `plan` (the tool's own
    plan name, or null; always null for Zed),
    `keyHint` (last 4 characters, API keys only);
  - `signedIn` (false after a 401 or a dead refresh token);
  - `follows`: which of the tool's surfaces this account is live in, e.g. `["app", "cli"]`;
  - `usage`: null, or `{ windows: [{ kind: "day" | "week" | "month" | "period", utilization,
    resetsAt, source: "api", readAt }] }`, plus the forecast fields from `pace.rs`.
- `haryx ai accounts --json` (the feed) gains the six providers, with `supports`:
  `switch: true`, `autoSwitch: true` (false for Zed), everything else false.
- Error `appRunning` `{ app, pids }` and exit code 3 for a switch blocked by an open editor.
- Fixtures: `packages/contracts/haryx/accounts-<id>.json` per provider, and `accounts-all.json`
  regenerated.

## Design

**One seam for all six**, `provider/swap/`. Six tools differ only in where the sign-in lives, how to
read who it is, and how to read usage, so they share one store and one switch flow:

| File | Job |
|---|---|
| `swap/store.rs` | `<store>/providers/<id>/accounts.json` (num, alias, identity key, email, plan, `rev`, `signedIn`) and one sealed sign-in per slot, through `credentials/sealed.rs` |
| `swap/tool.rs` | what a tool provides: read, write and clear the live sign-in; identity; process names and app bundle; sign-in command; usage; refresh |
| `swap/switch.rs` | lock, capture back, swap, reopen, switch log |
| `swap/add.rs` | park, sign in, capture, restore on cancel |
| `swap/live/` | the live stores: `file.rs` (atomic write, 0600, the tool's own lock file), `keychain.rs` (generic and internet passwords on macOS, Credential Manager, Secret Service), `vscdb.rs` (one `ItemTable` row), `toml.rs` (one key, via `toml_edit`) |
| `<id>.rs` | one adapter per tool, under 300 lines each |

Six implementations is the reason the tool trait exists. Codex and Gemini stay on their own code;
moving them onto the seam is a later refactor, not part of this plan.

**Capture back.** Every switch first reads the live sign-in. When it is the active slot's account,
HaryX seals it back into that slot, because the tool may have rotated its tokens since. For Kiro and
Grok this is what keeps a parked account alive.

**Refresh.** Only for usage readings and auto-switch of parked accounts, and only for tools whose
tokens expire (Grok, Cursor, Kiro, maybe Windsurf). The refreshed sign-in is sealed **before** use,
as Codex does. Zed and Copilot tokens don't expire, so they are never refreshed.

**Usage readings** reuse `poll_policy` (budgets, backoff) and `pace.rs`. A failing endpoint makes
that provider's windows `stale` with a `usageError`; it never fails `list`.

**Auto-switch** reuses `autoswitch/` with one policy per tool: switch when the tightest window
passes the threshold.
- CLI tools (Grok, Copilot): switch at once, as Codex does.
- Editor apps (Cursor, Windsurf, Kiro): switch at once when the app is closed. When it is open,
  never quit it: send a notification "Windsurf is out of daily quota. Switch to <next> and reopen?"
  with a button that runs the switch with `--reopen`.
- Zed: none, as it has no usage readings.

**Usage alerts** reuse the existing threshold alerts, fed from the same windows.

**Sync** (end-to-end encrypted `provider-credential` rows, the tool named inside the body):
- One row per account, matched across machines by an HMAC of its identity (user id or account id,
  never the token).
- **Static tokens** (Zed, Copilot, Windsurf API keys, Grok API keys): no lease. Newest `rev` wins.
- **Rotating tokens** (Grok OAuth, Kiro, and Cursor if task 12 finds rotation): the refresh lease.
  Move `provider/codex/lease.rs` to a shared `provider/lease.rs` that Codex keeps using unchanged,
  in wave 1 (task 0 found Grok rotates). Only the machine holding the lease refreshes and publishes
  `rev + 1`.
- A newer `rev` for a machine's **active** slot is installed into the live store only when the tool
  is not running; otherwise it waits.
- The known Codex limit applies too, and goes in the user guide: one account used live on two
  machines at once, with a rotating tool, signs one of them out.
- Older HaryX versions skip these rows: `sync/providers.rs` already ignores any `provider` other than
  its own.

**Safety, as for Codex.** Tokens are never printed, logged or put in JSON. Each tool's paths,
keychain names, endpoints and client ids sit behind one constant. `doctor` reports each tool's
version and which features work with it. A changed format degrades to "signed in, no usage" or
"Sign in again", and never crashes. Each live write keeps the previous value beside it
(`.haryx-previous`, as Antigravity does) until the tool has started on the new one.

**New dependency.** `rusqlite` with `bundled`, for `state.vscdb` (Cursor, Windsurf) and kiro-cli's
`auth_kv`. Windows has no `sqlite3` binary to shell out to, and the bundled build keeps one SQLite
version on all three OSes. Writes happen only with the app closed, in a transaction, after a
`PRAGMA integrity_check`.

**Logos.** HaryX draws its own simple glyph per provider in `ProviderLogo`, as it does today, and uses
no brand marks.

## Tasks

Tags: `[independent]` / `[depends: N]`, then the model. `[gate]` is a go/no-go point. Checks per
surface are in the table after the list.

### Wave 1 — Grok, Copilot CLI, Zed

0. `[independent][opus][gate]` **Spike, on this Mac and the Windows PC, with two accounts per tool
   from the owner.**
   - Grok: staging login with `GROK_HOME`, swapping `auth.json` under a running `grok`, refresh
     rotation, and the billing headers.
   - Copilot: the keychain account name, where the account list and last-used user live, whether
     `COPILOT_HOME` separates the keychain entry, and the `copilot_internal/user` headers.
   - Zed: the exact keychain and Credential Manager items, a swap plus restart, and whether a token
     still works after that account signs out elsewhere.
   - Read the live xAI terms (the fetch got 403).
   - Write the results into this plan. **Stop** if any tool cannot be switched safely.
1. `[depends: 0][sonnet]` Contract fixtures `accounts-grok/copilot/zed.json`, `accounts-all.json`,
   and pinning tests. Verify: `cargo test`.
2. `[depends: 1][opus]` `provider/swap/` store, tool trait, switch, add and capture back, with a
   fake tool for tests. Verify: `cargo test`.
2b. `[depends: 2][opus]` `appRunning` and `--reopen`; `Provider::{Grok, Copilot, Zed}`, the parser
   and dispatch. Move `codex/lease.rs` to `provider/lease.rs` with Codex's tests unchanged (task 0
   found Grok rotates refresh tokens). Verify: `cargo test`, Codex tests green.
3. `[depends: 2b][opus]` `swap/live/` file and keychain stores (adding internet passwords on macOS,
   Credential Manager targets and Secret Service attributes), with fakes for tests.
4. `[depends: 3][opus]` Grok adapter: OAuth and API key, identity, billing usage, refresh.
5. `[depends: 3][opus]` Copilot adapter: installing the sign-in with `copilot login --with-token`
   when task 0 confirms it makes that account active, the keychain swap otherwise; the env-var warning in `list` and `doctor`, quota usage.
6. `[depends: 3][opus]` Zed adapter: credential per OS, identity from the credential's user id, no
   network calls.
   - Tasks 4–6 touch only their own adapter file and tests, so they are independent of each other.
7. `[depends: 4,5,6][opus]` Feed rows, auto-switch policies (Grok, Copilot), alerts, and sync rows
   with the shared lease for Grok OAuth. Two-machine sync tests.
   - Done (2026-12-15). `haryx ai --provider grok|copilot auto [on|off] [--threshold N]` (50–100,
     default 95, off), kept in `providers/<id>/accounts.json`; `list` applies it, and so does the
     wake agent every 5 minutes. A Grok target is refreshed first under the lease; one this
     machine may not refresh is passed over. Alerts need no CLI change: the apps feed their
     threshold alerts from the same `windows`. Sync rows carry `identity`, so a machine takes a
     slot without the tool's server; a newer copy for the active slot waits in its slot while the
     tool runs and goes live on the next look after it closes.
   - The lease adds `leaseLive`: a machine where the Grok account is live takes the lease from one
     that only parks it, since the tool there refreshes it anyway. Two machines using one Grok
     account live at once is still not prevented (the Codex limit); the user guide must say so.
8. `[depends: 7][sonnet]` macOS app: provider table rows and glyphs, the Add flow (terminal sign-in
   or "Sign in in Zed, then come back"), the quit-and-reopen confirmation, Auto-switch sections,
   alerts, Remove wording, and the desktop widget (Grok and Copilot).
9. `[depends: 7][sonnet]` Windows app: the same, plus the tray flyout rows.
   - Tasks 8 and 9 are independent of each other.
10. `[depends: 8,9][haiku]` Docs: `user-guide.md` (including the two-machine limit and the Copilot
    env-var note), `roadmap.md`, `CHANGELOG.md` (noting the widget as macOS-only), the regenerated
    landing CLI reference, the provider list in `apps/landing/src/lib/providers.ts` (hero, features,
    roadmap and meta text read from it), and this plan's status.
11. `[depends: all][fable]` Security review of `swap/*` and the three adapters (token handling,
    logs, file modes), finish review of the merged tree, and the hand test on both machines with
    the owner's accounts.

### Wave 2 — Cursor, Windsurf, Kiro

Done: 12 (no-account spike: Cursor and Windsurf stop), 13 (as `sqlite_rows.rs`), 16, 17, 18, 19, 20.
Dropped: 14 and 15. Open: 21 (security review, finish review, hand test with two Kiro accounts).

12. `[depends: 11][opus][gate]` **Spike, both machines, two accounts per tool.**
    - Cursor: whether one token pair works in the app and in `cursor-agent`, refresh and rotation,
      usage schemas, and whether the app rewrites `state.vscdb` on quit.
    - Windsurf: the full `windsurfAuthStatus` shape, whether the key is re-issued, `hideDailyQuota`,
      and the Devin and Windsurf folders on Windows.
    - Kiro: social and Builder ID sign-ins, single-use refresh, the client-registration file,
      kiro-cli's `auth_kv` value, and the `GetUsageLimits` host and headers.
    - Cursor and Devin: whether the sign-in is still a plain `ItemTable` value or now
      `safeStorage`-encrypted (stop condition).
    - Read the Kiro and AWS terms (not found by the research).
    - **Stop** on any tool that cannot be switched safely.
13. `[depends: 12][opus]` `swap/live/vscdb.rs` and `toml.rs`, adding `rusqlite` (bundled), with
    integrity check, transaction and previous-value backup. Fixtures for the three providers.
14. `[depends: 13][opus]` Cursor adapter (app, and the CLI if task 12 allows).
15. `[depends: 13][opus]` Windsurf adapter (Devin then Windsurf folders, app and `devin` CLI).
16. `[depends: 13][opus]` Kiro adapter (IDE token file, kiro-cli `auth_kv`, lease mandatory).
    - Tasks 14–16 are independent of each other.
17. `[depends: 14,15,16][opus]` Feed, auto-switch with the "switch and reopen?" notification, alerts,
    and sync with the lease for rotating tools.
18. `[depends: 17][sonnet]` macOS app, as task 8, including the widget (Cursor, Windsurf, Kiro).
19. `[depends: 17][sonnet]` Windows app, as task 9. Tasks 18 and 19 are independent of each other.
20. `[depends: 18,19][haiku]` Docs, as task 10.
21. `[depends: all][fable]` Security review, finish review and hand test, as task 11.

## Per surface

| Surface | Change | Checks |
|---|---|---|
| CLI (macOS, Linux, Windows) | `provider/swap/*`, six adapters, `provider/lease.rs`, feed, sync, `rusqlite` (wave 2) | `cargo fmt --check`, `cargo clippy`, `cargo test`; hand test: add 2, switch, switch with the app open, sign in again, auto-switch, sync between the two machines |
| macOS app | provider rows and glyphs, Add flows, quit-and-reopen confirmation, Auto-switch sections, alerts, desktop widget | `swift build`, `swift test`; hand test with each editor open during a switch; installed from the DMG |
| Windows app | the same, plus tray flyout rows; no widget (macOS-only exception in `CLAUDE.md`) | `npm run check`, `npm test`, `cargo test` in `apps/windows/src-tauri`; hand test on the PC with Credential Manager |
| HaryX API | none: the lease lives in the end-to-end encrypted sync row | — |

Linux has the CLI only. Zed on Linux uses Secret Service. Cursor, Devin and Kiro on Linux are CLI
switching of the app's files with no app to reopen; this is written in `CHANGELOG.md` as a known
difference if task 0 or 12 finds it untestable.

## Risks

- **Undocumented interfaces everywhere.** Every usage endpoint, and the storage of Cursor, Windsurf
  and Kiro, can change with any update. Each sits behind one constant or parser, failures degrade to
  "no usage" or "Sign in again", and `doctor` names the tool version.
- **Writing into another app's database.** A `state.vscdb` write while the app runs would be lost,
  or would corrupt the database. Writes happen only after the app has quit (process check, then
  integrity check), inside a transaction, with the previous value kept.
- **Single-use refresh tokens (Kiro and Grok, maybe Cursor).** Any second refresher kills an account.
  Capture back on every switch, refresh-before-use sealing, and the lease are what protect it; the
  two-machine live case is detected and explained, not prevented.
- **Terms.**
  - GitHub allows one free account per person.
  - Zed may limit accounts used "to obtain additional … usage allowances … [or] circumvent limits".
  - Windsurf and xAI forbid sharing credentials.
  - Auto-switch is the owner's decision; the user guide says plainly that it is for accounts the user
    holds legitimately (a personal and a work plan), not for rotating free accounts.
  - HaryX makes no calls to Zed's servers.
  - Auto-switch treats Copilot like the other providers (owner's decision, 2026-12-14), so a user
    who rotates free Copilot accounts breaks GitHub's terms; the user guide says so.
  - Kiro, AWS and current xAI terms are read in the spikes before their wave ships.
- **Environment variables win** for Copilot (`GH_TOKEN` and the like): a switch does nothing while one
  is set. `list` and `doctor` say so.
- **Copilot tokens in sync.** A `gho_` token never expires and may carry GitHub scopes beyond
  Copilot, so a leaked sync key would expose the GitHub account, not just Copilot. The owner chose
  to sync it like the other static tokens (2026-12-14). The rows stay end-to-end encrypted, the
  user guide names this. *(Task 7, done: `remove` drops the slot here only. Its row stays on the
  server, so the other machines keep the account and its token, and this machine does not take it
  back. The guide says so.)*
- **Tokens in logs.** Never printed, logged or put in JSON; `keyHint` is 4 characters. Security review
  in tasks 11 and 21.

## Out of scope

- The other cockpit-tools platforms (CodeBuddy, Qoder, Trae, TraeWork, WorkBuddy, ZCode, T3 Code,
  Orca, MiniMax Code).
- Copilot inside VS Code, and Gemini Desktop.
- One profile per account (side-by-side app instances); the owner chose quit, switch, reopen.
- Usage history, sessions and handoff for the six tools: none keeps local transcripts HaryX can
  attribute yet.
- Team share and setup profiles for the six tools; the HaryX web dashboard (`apps/platform`).
- Moving Codex and Gemini onto `provider/swap/`.
