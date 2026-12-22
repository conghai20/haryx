# Roadmap

## Rust `haryx` CLI
Rebuild every claude-swap command in Rust (`cli/`, plan in `haryx-cli-plan.md`), drop-in compatible with `cswap`: same commands, flags,
prompts and `--json` shapes, verified against `packages/contracts/`. Port from `upstream/claude-swap/`
(MIT, pinned in `upstream/README.md`). Then switch the macOS app to call `haryx`, falling back to `cswap`.
Shipped in 0.1.0; both apps run `haryx`.

## Setup profiles
`haryx ai profile`: list, save, export, import and apply a Claude Code setup (skills, hooks, MCPs, plugins)
across machines through one file. Plan: [ai-profile-plan.md](ai-profile-plan.md).

## What every coding agent can use
`haryx ai profile agents` and the This machine table on Setup profiles: the skills, MCP servers and
plugins of every installed coding agent, read only. Shipped in 0.3.14 (part 1). Still to do: a hand
test on Windows for the paths the docs do not give, and Windsurf on a real install. Part 2, shipped
in 0.3.14: `ai profile agents share` gives one agent another's skills and MCP servers, and
profiles carry every agent's setup (`other-agents`) so machines compare and apply across every
agent. Still to do for both parts: a hand test on Windows, Windsurf on a real install. Plans:
[agent-inventory-plan.md](agent-inventory-plan.md), [agent-share-plan.md](agent-share-plan.md).

Part 3 adds global skill installation, updates, removal and adoption through `npx skills` on the
CLI, macOS and Windows. Manual Windows dialog testing remains open. See
[skill-install-plan.md](skill-install-plan.md).

## Continue a session on another account
When the account of a `haryx run` session runs out, end that stuck session and resume the same
conversation on another account in one click, in its group first. A plain `claude` session needs
none: it picks up a switched account by itself. Plan: [session-handoff-plan.md](session-handoff-plan.md).

## Usage history
Tokens and API-price cost by account, project, session and model, quota % over time, and a weekly
summary, from Claude Code's own transcripts, kept locally. Plan: [usage-history-plan.md](usage-history-plan.md).

## Gemini CLI and Antigravity CLI accounts
Gemini CLI accounts (API keys and Vertex AI projects): `haryx ai --provider gemini` with switch, run,
usage and sync. Antigravity CLI accounts (personal Google sign-ins): `haryx ai --provider
antigravity`, one agy profile per account, with quota. In the apps each is a provider section of
the one AI dashboard (below). Shipped in 0.3.12; Antigravity account names sync between machines signed in to the same Google
account. Still to do: a hand test on Windows. Plan:
[gemini-plan.md](gemini-plan.md).

## Codex CLI accounts
OpenAI Codex CLI accounts (ChatGPT sign-ins and OpenAI API keys): `haryx ai --provider codex` with
add (browser or device code), import, switch of the live sign-in (file, keyring or encrypted file
store), repair, 5-hour and weekly limits with alerts, opt-in auto-switch, run, sessions and handoff,
usage history, and end-to-end encrypted sync of the sign-ins with one refresher per account. In both
apps Codex is a provider section of the one AI dashboard (below). Shipped in 0.3.13. Still to do: a hand test with real ChatGPT accounts, and
a hand test on Windows. Plan: [codex-plan.md](codex-plan.md).

## Six more providers
Accounts, switching, usage bars, alerts, auto-switch and sync for six more coding tools, in two
waves: Grok Build, GitHub Copilot CLI and Zed first, then Cursor, Windsurf (Devin Desktop) and Kiro.
Editor apps are quit, switched and reopened. Wave 1 shipped in 0.5.0 on the CLI, macOS and Windows
(`haryx ai --provider grok|copilot|zed`): add, switch, alias, remove, sync, Grok's and Copilot's
monthly usage and opt-in auto-switch; Zed shows no plan or usage, because HaryX never contacts
Zed's servers. Still to do: a hand test with real accounts; Copilot's sign-in in Windows
Credential Manager (only the plaintext `config.json` sign-in is switched there). Wave 2: Kiro
shipped in 0.6.0 (`haryx ai --provider kiro`: the Kiro IDE and kiro-cli switch together, monthly
credits, auto-switch); still to do is a hand test with two real Kiro accounts. Cursor and Windsurf are
blocked: Cursor binds each session to a hardware device key and deletes the old key on every
sign-in, and Windsurf's sign-in is encrypted with a key bound to the machine.
Plan: [new-providers-plan.md](new-providers-plan.md).

## Second brain
An Obsidian vault in a private GitHub repository, synced both ways on every machine running HaryX:
`haryx brain` (init into a folder the user chooses, sync every two minutes in the background,
status, conflicts held back as Git markers until fixed, LFS for attachments), a Second brain page in
both apps with a quick Open in Obsidian button (also in the menu bar panel and tray), the repository
and the GitHub token carried to other machines by sync, a GitHub way in through the WeCoAp sign-in,
and a `second-brain` skill that tells every installed AI agent where the vault is. Linux gets the
sync command without a background installer. Shipped in 0.4.0; the WeCoAp GitHub link waits on the realm. Plan:
[second-brain-plan.md](second-brain-plan.md).

Notion as a connection (the whole vault and a Notion page tree kept in step both ways, so either
tool works on the same notes; drawings that never get conflict markers) shipped in 0.5.0, tested
against a real Notion workspace. Excalidraw (Excalidraw+ sync, excalidraw.com links) was
built and then dropped by the owner on 2026-12-15. Later: Notion
sign-in through WeCoAp OAuth instead of a pasted integration token. Plan:
[second-brain-connections-plan.md](second-brain-connections-plan.md).

Workflows: steps your AI agents follow in the vault (`_workflows/<name>/SKILL.md`, linked as skills
once applied on each machine), starting with **reading synthesis** (is an article worth keeping,
what it adds, what it contradicts, which knowledge notes it connects to, and merging several into
knowledge), and drafting one from a description with Claude Code or Codex running read-only in the
vault. Shipped in 0.6.0. Scheduled runs (daily, weekly or every N hours, read-only, the answer
saved as a note in `inbox/`) shipped in 0.6.1. Later: Gemini CLI, Antigravity, Grok, Copilot and
Kiro as drafters and runners once each has a verified read-only run; a workflow that may edit
notes by itself. Plan:
[second-brain-workflows-plan.md](second-brain-workflows-plan.md).

## One AI dashboard for every provider
The per-provider tabs are gone: Accounts, Usage, Sessions and Auto-switch show every provider
(Claude, Gemini, Antigravity, Codex) on one page, a section per provider, with a provider filter
shared by Accounts, Usage and Sessions, and App preferences › Providers to hide one. The menu bar
panel and the tray flyout have one row per provider. The CLI side is `haryx ai accounts`, which
lists every provider's accounts in one shape. Settings-style pages share one layout on both apps
(one column, a row per setting with its control on the right), and every provider's auto-switch
rules use the same block. Shipped in 0.3.13 on the CLI, macOS and Windows. Still to do: seeing
Usage, Sessions, Auto-switch, the side panel, Preferences and dark appearance on screen on macOS,
and everything on Windows. Plan: [unified-ai-dashboard-plan.md](unified-ai-dashboard-plan.md).

## HaryX account and sync
Sign in with a WeCoAp ID (GitHub, Google, Apple, or email and password; `haryx login`) and sync
settings, app preferences, account metadata, setup profiles and a monthly usage summary between your
machines, end-to-end encrypted with a passphrase. Each machine signs in to Claude itself. HaryX web
shows machines and consents, and the synced data once unlocked in the browser.
Backend: WeCoAp SSO (Keycloak) and the HaryX API in Vietnam. Plan:
[sso-platform-plan.md](sso-platform-plan.md); the sync engine's design stays in
[haryx-account-plan.md](haryx-account-plan.md).

Apple sign-in is configured on WeCoAp SSO (Services ID and key set, 2026-12-02).

Account mail (shipped: welcome, new sign-in, machine signed out, deletion warnings; unreleased:
the first sync upload from each new sign-in, withdrawal and sync-reset receipts, privacy policy
changed once `HARYX_POLICY_VERSION` is set, and opt-in **release mail**, a `mail_releases` consent
in the CLI, both apps and HaryX web, with a one-click unsubscribe link). Later:
- **Keycloak security mail** (password or 2FA changed, failed sign-ins): turn on the realm's
  `email` event listener. The realm is shared with other WeCoAp products, so decide that for all.
- **Weekly usage digest**: opt-in only, as a second mail consent beside `mail_releases`. (The
  apps already have a local weekly summary notification, on the Usage page.)

## Distribution
Homebrew (formula + cask), crates.io, an ad-hoc signed DMG on GitHub releases, and pip/npm wrapper
packages for the CLI on macOS, Linux and Windows.

Live: GitHub releases (CLI tarballs, DMG, Windows installers) with `install.sh` / `install.ps1`, which
since 0.3.2 look the latest version up at the HaryX API; crates.io, PyPI and npm (since 0.3.5); and
the Homebrew tap `conghai20/homebrew-tap` with the formula and the app's cask, which `publish.yml`
updates on each release (`HOMEBREW_TAP_TOKEN` and `PUBLISH_HOMEBREW` set 2026-12-01). Code signing is
out of scope (no Apple Developer ID or Windows code-signing certificate, decided 2026-12-07): the DMG
is ad-hoc signed and not notarized, the Windows installer is unsigned. Open: submitting the winget
manifests the release renders to `microsoft/winget-pkgs`.

## Future parts
- **Team view** on the HaryX API and HaryX web (both built for single users; see
  [sso-platform-plan.md](sso-platform-plan.md)). Changed 2026-12-03: a team admin can share
  setup-token and API-key accounts with members, encrypted end to end to each member, and the team
  shares one usage schedule per account; see [team-share-plan.md](team-share-plan.md).
- **iOS and Android**, native.
- **DevSecOps / SRE / Cloud** areas. Started 2026-12-22 with **CI secrets**: keep a GitHub Actions
  secret on the setup-token account with the most quota left (CLI, macOS and Windows; see
  [ci-secrets-plan.md](ci-secrets-plan.md)), shipped in 0.6.1. GitLab CI/CD variables built 2026-12-22 (next release). Later: a team secret.

## Windows support for the `haryx` CLI
The Rust CLI targets macOS, Linux and Windows, but these parts are macOS/Linux-specific today and need a Windows design:
- **Credential storage:** upstream uses the macOS Keychain / Linux files; pick a Windows store (Credential Manager or a protected file).
- **Running-session detection:** `CLAUDE_CONFIG_DIR` per process is read via libproc / `/proc` on macOS and Linux; Windows needs a process-environment equivalent or a different signal.
- **Terminal launch (`run`, quick actions):** map to Windows Terminal, PowerShell and cmd.
- **Paths:** `~/.claude-swap-backup` and `~/.claude` locations under `%USERPROFILE%`.
- **Packaging:** Windows builds of the prebuilt binaries for the pip/npm wrappers.

All five are built (2026-11-24), together with the Windows tray app on top; see
[windows-app-plan.md](windows-app-plan.md) for what changed from the plan and what is still open.

## Testing: Claude Desktop per account on Windows
Built as an experimental, off-by-default setting (plan and checklist:
[desktop-windows-plan.md](desktop-windows-plan.md)). An earlier test found Desktop 6.28899.6 keeps
its sign-in outside `--user-data-dir` when launched through the `claude-desktop.exe` alias
([windows-app-plan.md](windows-app-plan.md)); this build launches `claude.exe` by path with its own
cache folder, as `claude-multi-account` does. The hardware checklist decides whether it ships on
or is removed.
