# HaryX user guide

HaryX is a control center for your Claude Code accounts. It shows each account's 5-hour and weekly
usage, picks which account Claude Code is signed in as, signs expired accounts back in, runs Claude
as a given account per folder or per terminal window, and carries your Claude Code setup (skills,
hooks, MCP servers, plugins, history) from one machine to another.

It also keeps accounts for other coding agents: [Gemini CLI](#gemini-cli-accounts),
[Antigravity CLI](#antigravity-cli-accounts), [Codex CLI](#codex-cli-accounts), and
[Grok Build, GitHub Copilot CLI and Zed](#grok-github-copilot-and-zed-accounts).

HaryX comes in four parts that share the same data:

| Part | What it's for | Runs on |
|---|---|---|
| **`haryx`** (CLI) | Everything, from the terminal | macOS, Linux, Windows |
| **HaryX for macOS** | Menu bar app and Dashboard | macOS 26+, Apple silicon |
| **HaryX for Windows** | System tray app and Dashboard | Windows 10 22H2 / 11, x64 or ARM64 |
| **HaryX web** | Accounts, usage, profiles, machines and teams in a browser | [haryx.wecoap.com/platform](https://haryx.wecoap.com/platform/) |

Both desktop apps drive the same `haryx` CLI underneath, so everything you do in an app has a
matching terminal command.

---

## 1. Before you start

HaryX is an independent project. It is not made or supported by Anthropic.

- **HaryX sends no model requests of its own.** It stores Claude Code logins on your machine, reads
  usage, and picks the account the official Claude Code uses. The one exception is Wake, which you
  turn on per account: it sends the smallest possible request to start a new 5-hour window.
- **Auto-switch is off by default.** It only moves work between accounts after you turn it on.
- **Run one account switcher only.** Claude refresh tokens rotate: if cswap and haryx (or two
  machines) hold the same login, a refresh on one side signs the other out ("re-login needed"). If
  you use cswap, move over with `haryx ai import --from-cswap` and stop using cswap.

---

## 2. Install

### macOS (app and CLI)

Open Terminal and run:

```sh
curl -fsSL https://raw.githubusercontent.com/conghai20/haryx/main/scripts/install.sh | sh
```

The script downloads the latest DMG, checks its SHA-256, installs `HaryX.app` into `/Applications`,
links the `haryx` command into `~/.local/bin` (adding that folder to PATH in your shell profile when
it is missing; open a new terminal to use it) and opens the app. A `haryx` you already installed
another way is left alone; `HARYX_NO_PATH=1` skips this step.

Other ways:

- **Homebrew:**
  ```sh
  brew trust conghai20/tap
  brew install --cask conghai20/tap/haryx
  ```
- **DMG:** download `HaryX-<version>.dmg` from
  [GitHub Releases](https://github.com/conghai20/haryx/releases) and drag HaryX into Applications.

The app is not notarized, so macOS blocks the first launch after a DMG or Homebrew install. Go to
**System Settings › Privacy & Security** and click **Open Anyway**, or run
`xattr -dr com.apple.quarantine /Applications/HaryX.app`.

On first launch the app offers to install the `haryx` command. It links it into `~/.local/bin` and,
when a new terminal would run another `haryx` (say an older Homebrew one) or none, adds a marked block
to your shell's startup file (`~/.zshrc`, `~/.bash_profile`, or fish's `conf.d/haryx.fish`) that puts
that folder first on PATH. No password is needed, and the other `haryx` stays installed.
**App preferences › Terminal command** shows which `haryx` a new terminal runs, installs it later
(**Install** or **Use HaryX's**), and **Remove** takes the link and the block away again. The command
points inside the app, so updating the app updates the command too.

### Windows (app and CLI)

Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/conghai20/haryx/main/scripts/install.ps1 | iex
```

The script installs HaryX for the current user (no admin rights needed) and starts the tray app.

If you download `HaryX-<version>-x64-setup.exe` (or `-arm64-setup.exe`) in a browser, SmartScreen
warns because the installer is not signed: click **More info › Run anyway**.

The installer adds the app's own `haryx` to your user PATH, so any terminal opened after the install
can run `haryx`. Uninstalling takes it off again.

### CLI only (macOS, Linux, Windows)

Pick one:

```sh
brew trust conghai20/tap && brew install conghai20/tap/haryx   # macOS, Linux
npm install --global @conghai20/haryx
pipx install haryx
cargo install --locked haryx
```

### Updates

Both apps check for a new version every hour, post a notification, and show "HaryX X is available"
with an Install button in the menu bar or tray.
In **About & updates**, choose: install automatically (download in the background, install on quit),
notify only (the default), or only when you check. A separately installed CLI updates with
`haryx upgrade`.

### Where data is kept

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/HaryX` |
| Linux | `$XDG_DATA_HOME/haryx` |
| Windows | `%LOCALAPPDATA%\haryx` |

Set `HARYX_HOME` to use another folder.

---

## 3. Quick start

You need Claude Code installed and signed in to at least one account. Check with `haryx ai doctor`;
`haryx ai doctor --fix` installs Claude Code when it is missing. Without Claude Code, signing in from
the app offers **Install Claude Code** instead.

1. **Add the signed-in account:** `haryx ai add`
   (the app offers to add the current account the first time it opens).
2. **Add another account:** `haryx ai login` opens a browser to sign in; the account in use stays as
   it is. In the app: **+** / **Sign In New Account**.
3. **See usage:** `haryx ai list` shows each account with its 5-hour and weekly %.
4. **Switch accounts:** `haryx ai switch 2` (number, email or alias). In the app: **Switch** on the
   account.

Common commands:

```sh
haryx ai switch --strategy best    # switch to the account with the most quota left
haryx ai run 2 -- --resume         # run Claude as account 2, in this terminal only
haryx ai map 2                     # this folder always runs as account 2
haryx ai login 3                   # fix "re-login needed" on account 3
haryx ai alias 2 work              # give account 2 the short name "work"
haryx ai auto                      # switch automatically at a threshold (optional)
haryx                              # open the terminal dashboard (TUI)
haryx ai help                      # every command
```

---

## 4. macOS app

### Menu bar

The menu bar icon is the mascot of the account in use, with its 5-hour usage %. The mascot shows
the account's state:

| State | Meaning |
|---|---|
| Breathing, blinking | Idle |
| Walking | A Claude session is running as this account |
| Sweating | 90% or more of the quota used |
| Sleeping | The account is disabled |
| Error | Needs signing in again |

Click the icon to open the panel:

- one row per provider; the open one shows its full reading (the account in use, then the others,
  each led by its tightest window, "% used");
- **Switch** (best / next / next-available), the **Auto-switch** toggle, **Refresh**;
- **+** to add an account for any provider;
- quick terminal actions, such as "Run Claude as account N".

The animated menu bar mascot uses about 4% CPU; turn it off in
**App preferences › Show animated mascot in the menu bar** if you like.

### Signing in

**Sign In Again** appears on an account that needs signing in again; **Sign In New Account** adds
one. Sign-in runs in its own window, with the sign-in link (Open / Copy), a field for the code, and
the result.

Beside **Sign In Again**, **Set Setup Token** replaces the login with a setup token instead. It is
handy for an account synced from another machine that has no login on this one, and it keeps the
account's alias, groups, priority and folder mappings.

### Dashboard

Open it from the panel. One dashboard covers every provider (Claude, Gemini, Antigravity, Codex):
there are no per-provider pages. The sidebar has four groups:

**Monitor**
- **Accounts**: every provider's accounts on one page, a section per provider. Every account uses
  the same card and the same side panel (Switch, Rename, Sign In Again, Remove, plus what its
  provider adds). For Claude that is also force switch, enable/disable, switch threshold,
  priority, move and swap, run Claude as the account and its running sessions; Claude accounts
  can be gathered into groups. Each card leads with its tightest window ("% used"); the mascot
  (species and colour under Advanced in the side panel) carries its provider's logo. **Add Account**
  in the page header adds an account for any provider. A provider's section folds from its header; a folded header still shows its
  error and how many accounts are at or near their limit.
- **Usage**: usage history per provider: tokens by day, account and model, and the cost at API
  prices. A card whose week has fewer than two readings says "Not enough readings yet" instead of
  drawing an empty chart.
- **Sessions**: Claude Code sessions running now and their accounts, and Codex's recent sessions.
  **Continue** moves a session to another account when the current one runs out of quota.

A filter row at the top of Accounts, Usage and Sessions (All, then each shown provider with its
account count) is one choice for all three pages, remembered on this machine. It is hidden while
only one provider shows.

**Automate**
- **Auto-switch**: one rule block per provider (Claude, Codex, Antigravity) and Claude's live event
  log (see [Auto-switch](#auto-switch)).
- **Wake**: start the next 5-hour window as soon as the last one resets (per account, off by
  default), with quiet hours and a weekly cap to skip. For Claude.
- **Folder mappings**: tie folders to accounts. For Claude.
- **CI secrets**: keep a GitHub Actions secret or GitLab CI/CD variable on the setup-token account
  with the most quota left
  (see [CI secrets](#ci-secrets)). For Claude.

**Set up**
- **Setup profiles**: **This machine** shows every coding agent installed here (Claude Code, Codex,
  Gemini CLI, Antigravity, OpenCode, GitHub Copilot, Cursor, Windsurf) and which skills, MCP servers
  and plugins each can use, which it lacks and where two hold different copies; compare it with a
  saved profile. Open **Saved profiles** to compare your current `~/.claude` with saved profiles, with warnings (broken hooks,
  exposed secrets, missing secrets); save a snapshot, export, import, preview the apply plan, apply,
  and roll back the last apply. Saved profiles are for Claude Code. **On the server** keeps up to 3
  saved profiles on your HaryX account, up to 1 GB each (encrypted; secrets redacted, no history): **Upload to sync**
  on a saved profile (on Windows, in its More menu) puts it there, **Get** brings one back as a saved
  profile (asking before replacing one of the same name; it is not applied), **Remove** deletes the
  server's copy. It needs sign-in and unlocked sync ([section 7](#7-sync-between-machines-optional)).
  HaryX web can upload one too: **Profiles**, then **Upload a profile** with a file from
  `haryx ai profile export`.
- **AI settings**: every `haryx ai config` key, **Live usage** (the Claude Code statusline),
  notifications, the terminal HaryX opens (Terminal, iTerm2, Warp, Ghostty, kitty, WezTerm,
  Alacritty) and its shell, and Claude Desktop.
- **Backup & maintenance**: the **Doctor** report (Claude Code, the sign-in, Claude Desktop, and how
  to fix each problem), export/import accounts, import usage from another machine, unclaimed
  credentials, upgrade, erase all data.

**HaryX**
- **Team**: teams, members, invites and shared accounts (see [Teams](#teams-share-token-accounts)).
- **App preferences**: launch at login, theme, **Providers** (show or hide each provider), the menu
  bar (how often usage is read, the 5-hour %, the animated mascot), and the `haryx` terminal
  command.
- **About & updates**: version and how updates are installed.

**HaryX account** (WeCoAp ID sign-in, sync, consents) is at the foot of the sidebar.

Hiding a provider in **App preferences › Providers** only hides it in the dashboard and the menu bar
panel; its accounts and its auto-switch keep working. A provider shows once it has an account. The
choice syncs (`providers.hidden`).

### Settings pages

Every settings-style page (Auto-switch, Wake, Folder mappings, Setup profiles, AI settings,
Backup & maintenance, Team, App preferences, About & updates) is one left-aligned column. Each
setting is a row: its name and a one-line description on the left, its control on the right. On/off
settings are switches. The Windows app lays them out the same way.

On **Team**, Leave team and Delete team (admins only) are red, set apart from Rename and the other
actions, and ask before they act. Revoking an invite asks too.

### Desktop widget

Add **Claude usage** (HaryX) from the widget gallery: right-click the desktop › Edit Widgets, or
Notification Center › Edit Widgets. The small size shows the active account's 5-hour and weekly
usage with reset times; the medium size shows two accounts. It updates whenever HaryX reads usage,
so the app must be running. macOS only.

### Notifications

Each kind can be turned on or off: account switched, usage at 80% / 95% or forecast to run out
(the 5-hour window as well as the weekly one), usage rising on an account no Claude session on this
computer uses (claude.ai, another computer or a teammate), needs signing in again / sign-in about to
expire / plan expired, quota reset, Claude session ended (1 minute or longer) or waiting for you
(a permission prompt or a question), auto-switch failed or every account out of quota.

### Claude Desktop per account

**Set Up / Open Desktop** on an account card opens Claude Desktop on that account's own data folder.
From the terminal: `haryx ai desktop open <account>`.

- **macOS:** one Desktop runs at a time. Opening another account quits the running one first
  (`--relaunch` on the command line).
- **Windows (experimental, off by default):** turn on AI settings › Claude Desktop › "Claude Desktop
  per account". Each account's Desktop opens next to the others, with its own taskbar button and
  the account's mascot as icon; **Show Desktop** brings an open one to the front. If the browser
  does not come back to Desktop after signing in, sign in with a login code. Not yet proven that
  each folder keeps its own sign-in on Windows: if a second account's Desktop opens already signed
  in as the first, turn the setting off.

Without Claude Desktop installed, AI settings says so with Anthropic's download link
([claude.com/download](https://claude.com/download)), and the Desktop button offers it too.

---

## 5. Windows app

The app lives in the system tray (bottom right). Unlike macOS, the tray icon shows no %.

### Flyout

Click the tray icon to open the flyout:

- one row per provider, laid out as the macOS panel: the open one shows the account in use, then
  **Others** with **Use** / **Sign In** / **Run**;
- **+** to add an account for any provider;
- a quick terminal menu.

### Dashboard

The same groups, pane names and order as on macOS: **Monitor** (**Accounts**, **Usage**,
**Sessions**), **Automate** (**Auto-switch**, **Wake**, **Folder mappings**, **CI secrets**), **Set up**
(**Setup profiles**, **AI settings**, **Backup & maintenance**) and **HaryX** (**Team**,
**App preferences**, **About & updates**). **HaryX account** is at the foot of the sidebar. Each
pane works as described for macOS, with the same provider filter and the same settings layout;
Wake can also be turned on per account from the account's details panel. **App preferences** has
**Tray** where macOS has **Menu bar**.

### Install and sign-in windows

Installing a tool (Claude Code, Gemini CLI, Antigravity CLI) and signing in run in their own
windows. Each shows the HaryX lockup and a progress row with the current step and a staff. The
command's log stays behind **Show details** until there is output or an error.

---

## 6. HaryX web

Address: [haryx.wecoap.com/platform](https://haryx.wecoap.com/platform/). The web is optional and has
data only once you turn on sync (section 7).

1. **Sign in** with your WeCoAp ID. If the browser is already signed in to WeCoAp, the page opens
   without a redirect.
2. **Unlock** with your **Sync passphrase** (the one you set on your first machine). Decryption
   happens in the browser; the server never sees the passphrase or the key.

Pages:

| Page | Shows | Needs unlock |
|---|---|---|
| **Accounts** | Every account of every tool, the machines that have it, and Claude's latest 5-hour / weekly readings | Yes |
| **Usage** | Usage reports by day, account and model | Yes |
| **Profiles** | Synced setup profiles | Yes |
| **Team** | Teams, members, invites and shared accounts (no tokens) | For account names |
| **Machines** | Signed-in machines (name, OS, HaryX version, last seen) | No |
| **Privacy** | Consents (sync, machines, release mail) with their history, allow or withdraw one, download your data | No |

The web is read-only. Switching accounts, signing in to Claude and running sessions still happen on
your machines.

---

## 7. Sync between machines (optional)

```sh
haryx login                        # sign in to WeCoAp ID in the browser (--no-browser over SSH)
haryx account consent grant sync   # allow sync
haryx sync unlock                  # first machine sets the sync passphrase; later machines enter it
haryx sync                         # sync now
haryx sync profile push work       # push a setup profile (secrets redacted, no history)
haryx sync profile list            # the server keeps up to 3; pull NAME [--force], remove NAME
```

In the app, **HaryX account** does all of this; setup profiles go up and come back in **Setup
profiles › On the server**.

**What syncs** (end-to-end encrypted, opened only by your passphrase): settings, app preferences,
account settings, API-key and setup-token accounts, the list of accounts on each machine (no tokens),
setup profiles, and a monthly usage summary per machine (tokens by day, account and model; 5h/7d readings; never a project path, a session id or
conversation content).

**Never leaves your machine:** browser Claude logins and conversation content. Each machine signs in
to Claude itself; accounts from your other machines show up so you can sign them in here.

**When a sign-in here has expired:** if another machine holds a setup token for that account, the next
sync puts the token in place of the expired login and keeps the account's settings. A login that still
works is never replaced.

**Removing an account from every machine:** `haryx ai remove work --everywhere` for Claude, or
`haryx ai --provider codex remove work --everywhere` for another tool. In the apps, choose **Remove
from all machines**. It is removed here at once, and on each other machine when it next syncs. For
Antigravity that includes the account's conversations and settings on those machines. A machine keeps
the account while it has a live session, or until it runs a HaryX version with this feature. To have
the account back, add it again on any machine.

**Privacy:**
- Showing your machines on HaryX web is a separate consent from sync.
- Withdrawing a consent deletes that data on the server, and HaryX mails you a receipt.
- Release mail (an email when a new HaryX version is out) is a third consent, off until you allow
  it: `haryx account consent grant mail_releases`, the **Email me about new HaryX versions** switch
  in the app, or HaryX web's Privacy page. Each mail has an unsubscribe link; withdrawing it erases
  nothing.
- Account mail goes to your verified WeCoAp address without a consent: a welcome, new sign-ins, the
  first sync upload from each new sign-in, machines signed out, withdrawal and sync-reset receipts,
  privacy policy changes, and warnings before unused data is erased.
- `haryx account export` downloads everything the server holds about you.
- The servers are in Vietnam (`sso.wecoap.com`, `haryx.wecoap.com`).

If you forget the passphrase, synced data can't be decrypted again; keep it somewhere safe.

---

## 8. Move your Claude Code setup to another machine

```sh
haryx ai profile show                                       # what's in ~/.claude, with warnings
haryx ai profile export work.haryx-profile                  # export to a file; secrets redacted
                                                            # (--secrets encrypts and keeps them)
haryx ai profile import work work.haryx-profile --dry-run   # on the other machine: preview
haryx ai profile import work work.haryx-profile --apply     # apply (backs up first)
haryx ai profile rollback                                    # undo the last apply
```

A profile holds settings, hooks, skills, agents, commands, rules, plugins, MCP servers, memory
files, the other files in `~/.claude`, and history (`--no-history` leaves it out). Logins, signed
files, the whole `~/.claude.json` and caches go in only when you choose. Everything that can run code
is listed for you to confirm before it is applied.

In the app, **Profiles** does all of this.

### What each coding agent can use

```sh
haryx ai profile agents                    # skills, MCP servers, plugins: one column per agent
haryx ai profile agents --gaps             # only what some agent lacks or holds a different copy of
haryx ai profile agents --kind mcp         # skill, mcp or plugin
haryx ai profile agents --against work     # also compare with the saved profile 'work'
```

It reads each agent's own files and changes nothing. A skill counts for every agent that reads the
folder it sits in: Codex, Gemini CLI, OpenCode, Copilot, Cursor and Windsurf all read
`~/.agents/skills`, Antigravity does not. MCP servers show their program or host and the names of
the variables they are given, never the values. The comparison with a saved profile covers every agent
the profile carries (a profile saved by an older HaryX carries Claude Code only).

### Give one agent what another has

```sh
haryx ai profile agents share --to antigravity --dry-run     # what would be written; nothing changes
haryx ai profile agents share --to antigravity               # asks, then writes (backup first)
haryx ai profile agents share --to codex --kind mcp --name github
haryx ai profile agents share --to codex --name review --replace   # replace Codex's different copy
haryx ai profile rollback <backup id>                        # undo; the id is printed after a share
```

A skill is linked to its one real folder, so a change shows up in every agent. An MCP server is
written in the target agent's own format; a server that holds a token or key is copied with it,
and the plan says which file it goes into. A file with comments (Copilot's or VS Code's JSON) is
never rewritten: the plan shows the block to paste yourself. Skills that come from a plugin or ship
with an agent are not shared.

**Install and manage global skills.** Install [Node.js](https://nodejs.org) 20 or newer first.
In **Setup profiles → This machine**, select **Skills → Install skill…**. Enter a trusted
`owner/repo` or HTTPS repository URL. Leave names blank for all skills or separate names with
commas. All installed agents start selected. Agents that read the same shared folder may see
the same skills even when unticked. HaryX checks the names in a temporary home before installing.
If any name already exists, select that row instead or install only the new names.

Select a skill to copy its install command or choose **Update**. **Remove…** lists the agents
that will lose it. For a hand-installed skill, choose **Set source…**, verify the suggested
repository if there is one, then choose **Compare**. **Adopt** replaces local changes and
records the source. Update and adoption save the original copies under the HaryX store’s
`profiles/.backups` directory. The install window prints the path. Each backup’s `paths.json`
lists the original locations in order, starting at folder `0`. Restore a copy manually from there.
Manage built-in and plugin skills through their original installer.

```sh
haryx ai profile agents install owner/repo --skill example --to claude-code
haryx ai profile agents update example
haryx ai profile agents remove example --yes
haryx ai profile agents adopt local-skill owner/repo --dry-run
haryx ai profile agents adopt local-skill owner/repo --yes
```

In the app, select a row in **This machine** and use **Add to …** or **Replace …'s copy** in the
side panel, or open an agent's column heading for **Copy the skills … lacks** (MCP servers on that tab). The
key under the table says what each mark means, and the arrow keys move through the rows. A preview comes first, and
**Undo** stays on screen after the share.

Profiles now also carry the other agents' skills and MCP servers (**Other agents**, on by
default), so `export`/`import`, `apply` and `sync profile push/pull` move them to another machine.
Leave them out with `--exclude other-agents`.

---

## 9. More features

### Auto-switch

`haryx ai auto` (or the app's toggle) watches the account in use and, at its threshold, switches to
another of your accounts. Tune it per account:

```sh
haryx ai threshold 2 85      # account 2 switches away at 85%
haryx ai priority 3 10       # prefer account 3 (higher is picked first)
haryx ai disable 4           # leave account 4 out of the rotation
```

When an account runs out of quota, HaryX can offer to continue the running session on another
account (`haryx ai sessions continue <pid>`).

In the apps, the **Auto-switch** page has the same rule block for each provider:

- an **Auto-switch** on/off row;
- **Switch away at**, a stepper in % (Claude 50–99.9, Codex 50–100). Antigravity has no threshold:
  its switch is **Run picks most quota** (see [Antigravity CLI accounts](#antigravity-cli-accounts));
- a staff preview of the account's usage with a marked "switches here" line at the threshold you
  chose.

Less-used options sit behind **Advanced**, closed by default; the page remembers whether you opened
it. For Claude: **Weekly switch line**, **Headroom margin**, **Check every**, **Wait between
switches**, **Failed checks before quarantine**, **Include API-key accounts**, **Also watch model
limits** and **Dry run**; **Pick the next account by**, **Always start when HaryX launches** and
**Check once now** stay in view. For Codex: **Include API-key accounts** (an API key takes over once
every ChatGPT account is spent). Every Claude option is also a
`haryx ai config` key:

| In the app | Config key |
|---|---|
| Switch away at | `autoswitch.threshold` |
| Weekly switch line | `autoswitch.weeklyThreshold` |
| Pick the next account by | `autoswitch.strategy` (best, weekly-first, consume-first, priority-consume-first) |
| Check every | `autoswitch.intervalSeconds` |
| Wait between switches | `autoswitch.cooldownSeconds` |
| Headroom margin | `autoswitch.hysteresisPct` |
| Failed checks before quarantine | `autoswitch.unhealthyTicks` |
| Include API-key accounts | `autoswitch.includeApiKeyAccounts` |
| Also watch model limits | `autoswitch.model` |

Codex's rules use `haryx ai --provider codex auto` (see [Codex CLI accounts](#codex-cli-accounts)).

### Wake

```sh
haryx ai wake on 2 work                                   # turn on for account 2 and "work" ('all' = every account)
haryx ai wake status
haryx ai wake config --quiet 01:00-06:00 --weekly-cap 85  # quiet hours and weekly cap
haryx ai wake install                                     # macOS: background job that checks every minute
```

As soon as a 5-hour window resets, HaryX sends the smallest possible request to start the next one,
so the clock runs while you're away. It skips when the window has already started, during quiet
hours, and once weekly usage reaches the cap (90% by default). In the apps, the weekly cap shows
the same staff preview as Auto-switch, with a "skips here" line at the cap.

### CI secrets

```sh
haryx ai ci add acme/app                 # CLAUDE_CODE_OAUTH_TOKEN, the account with most quota left
haryx ai ci add acme/app --group ci      # choose only among accounts in group "ci"
haryx ai ci add acme/site --env prod --account 3   # pin one account; an API key goes to ANTHROPIC_API_KEY
haryx ai ci status
haryx ai ci sync                         # move secrets whose account runs low
haryx ai ci remove acme/app              # add --delete-secret to delete it on GitHub too
haryx ai ci add --gitlab acme/backend/api --env 'review/*'   # a GitLab CI/CD variable
```

Keeps a GitHub Actions secret, the one `anthropics/claude-code-action` reads, filled with one of
your setup-token accounts, and moves it to the account with the most quota left when the one it
holds passes its auto-switch threshold (90% used by default; `haryx ai threshold` sets it per
account). It pushes through the GitHub CLI: sign in with `gh auth login`
first; HaryX keeps no GitHub credential and never puts a token on a command line. Make a setup
token with `claude setup-token` and add it with `haryx ai add-token`. Browser logins are refused,
because their tokens change on refresh. API keys have no quota window, so they are pinned to one
target.

For GitLab, add `--gitlab` (a gitlab.com URL implies it). HaryX keeps a masked, raw CI/CD variable
filled through the GitLab CLI: sign in with `glab auth login` first. The project may sit in nested
groups (`acme/backend/api`), `--env` takes an environment scope (`*`, `production`, `review/*`), and
the variable keeps the case you give it. GitLab target ids start with `gitlab:`, as in
`gitlab:acme/backend/api:CLAUDE_CODE_OAUTH_TOKEN`; use that id with `remove` and `sync`.

A sync that has nothing to change does not contact GitHub or GitLab. The apps run it every 5 minutes while
you have targets, under **Automate › CI secrets**, and post a notification when a secret moves to
another account. Without the apps, run `haryx ai ci sync` from cron on a machine that stays on.

### Claude Code statusline

`haryx ai statusline install` shows live usage and the account name in Claude Code's statusline. In
the apps, it is the **Live usage** switch. While its readings keep coming, HaryX does not ask the
usage endpoint about that account. Near the switch line it asks again after a minute with no new
reading, because a session refused at its limit hands over none.

### Usage history

```sh
haryx ai usage report    # tokens and cost at API prices, by account/project/session/model/day
haryx ai usage quota     # 5-hour and weekly readings over time
haryx ai usage summary   # this week per account: tokens, cost, times out of quota
```

History is read from Claude Code's own transcripts and stays on this machine.

In the apps, **Weekly summary notification** on the Usage page (off by default) sends that summary
as a notification once every seven days. It is local to the app: no mail is sent.

### Token accounts

`haryx ai add-token` registers a setup token or an API key (paste the token, or `-` to read it from
stdin).

### Gemini CLI accounts

HaryX also keeps accounts for Google's Gemini CLI: **API keys** and **Vertex AI projects**. Since
2026-06-18, personal Google sign-ins (free, Google One AI Pro and Ultra) use Antigravity CLI
instead: see [Antigravity CLI accounts](#antigravity-cli-accounts). HaryX never stores or reads a
Google login.

```sh
haryx ai --provider gemini add-key --alias work        # asks for the key (or '-' reads stdin)
haryx ai --provider gemini add-vertex --project my-proj --location us-central1 --alias gcp
haryx ai --provider gemini list
haryx ai --provider gemini switch work                 # the account a plain `gemini` uses
haryx ai --provider gemini run gcp -- -m gemini-4-neon # this folder, as that account
haryx ai --provider gemini usage --by model --since 7d # tokens and estimated API cost
haryx ai --provider gemini doctor                      # Gemini CLI installed and new enough
haryx ai --provider gemini install                     # install or update Gemini CLI
```

- No Gemini CLI yet? `install` runs `npm install -g @google/gemini-cli@latest` (Node.js 20 or newer),
  or `brew install gemini-cli` on a Mac with Homebrew and no Node.js. Both put `gemini` in a folder
  that is already on your PATH. In the apps, **Install Gemini CLI** on the Gemini section of
  **Accounts** runs it in HaryX's install window; **Check Again** reads the result.

- Let `add-key` ask for the key, or pipe it in with `-`: a key typed on the command line stays in
  your shell history. Keys shorter than 16 characters are refused.
- Keys are stored like Claude API keys: in the Keychain on macOS, in protected files elsewhere.
  A Vertex project without `--key` signs in with your Application Default Credentials
  (`gcloud auth application-default login`).
- `switch` writes HaryX's own lines at the end of `~/.gemini/.env` and sets the auth type in
  `~/.gemini/settings.json`; your other lines and settings are kept. A project's own `.env`, or
  `GEMINI_API_KEY` exported in your shell, still wins over it, because that is how Gemini CLI
  reads them. `run` always uses the account you name.
- `run` gives each account its own Gemini CLI folder (it needs Gemini CLI 0.25 or newer), shares
  your extensions, commands, skills, agents, `GEMINI.md` and trusted folders with it, and passes
  the key only to that session.
- `usage` reads Gemini CLI's own session files. The cost is an estimate at Google's published API
  prices; your Google bill is the real figure.
- With sync on, Gemini accounts travel to your other machines end to end encrypted, like Claude
  token accounts.
- In the apps, Gemini accounts are a section of **Accounts** and **Usage** (pick **Gemini** in the
  filter to see only them); **Add Account › Add Gemini API Key…** or **Add Vertex Project…** adds
  one. The menu bar panel (tray flyout on Windows) has a Gemini row.
- Auto-switch, wake, sessions and profiles are not available for Gemini.


### Antigravity CLI accounts

Personal Google sign-ins (free, Google One AI Pro and Ultra) work in Google's Antigravity CLI
(`agy`). HaryX gives each account its own Antigravity profile, so several Google accounts stay
signed in side by side, and runs the unmodified `agy` in the one you pick.

```sh
haryx ai --provider antigravity install             # Homebrew on a Mac that has it, else Google's installer
haryx ai --provider antigravity add --alias personal # opens agy: sign in with Google, then /exit
haryx ai --provider antigravity list                 # each account's email, or "not signed in"
haryx ai --provider antigravity usage                # quota left per account (weekly and 5-hour)
haryx ai --provider antigravity run personal         # agy as that account, in this folder
haryx ai --provider antigravity auto on              # a run without an account picks the one with most quota left
haryx ai --provider antigravity run                  # with auto on: the account with most quota left
haryx ai --provider antigravity login personal       # sign in to it again
haryx ai --provider antigravity remove personal      # the account and its profile
```

- In the apps, Antigravity accounts are a section of **Accounts** and **Usage** (pick
  **Antigravity** in the filter to see only them). **Add Account › Add Google Account…** opens
  HaryX's sign-in window, where agy asks you to sign in with Google; paste the authorization code
  there if it asks for one. agy has no active account, so every sign-in is an equal card: click one
  for its quota by model, with **Run…** and **Sign In Again**; **Rename** and **Remove** are in its
  **⋯** menu. The menu bar panel (tray flyout on Windows) has an Antigravity row with the same
  accounts.
- **Run picks most quota** (Antigravity's switch on **Auto-switch**, or `auto on`) makes a run without an account
  start as the signed-in account with the most quota left: the lowest window of each account is
  compared, and the highest wins. It picks when agy starts; a session already running keeps its
  account, and a plain `agy` is never switched.
- Each profile is a folder `~/.gemini/haryx-agy-<number>/` with that account's sign-in,
  conversations and settings. Remove deletes the folder. A plain `agy` keeps its own login and is
  not switched.
- HaryX never opens the sign-in. It only checks that a profile is signed in, reads the account's
  email from agy's own log, and asks `agy usage` for quota.
- This rests on two agy options Google does not document (`--app_data_dir` and file token
  storage), tested with agy 1.5.23; `doctor` names the oldest version known to work. Sign-ins
  never sync, but an account's name does: it travels between machines whose Antigravity profiles
  are signed in to the same Google account. A name for an account this machine has not signed in
  to creates nothing here.

### Codex CLI accounts

HaryX keeps accounts for OpenAI's Codex CLI: **ChatGPT sign-ins** (each with its plan's 5-hour and
weekly limits) and **OpenAI API keys** (billed per token, no plan limits). As with Claude Code, a
switch changes the sign-in Codex itself uses, so a plain `codex`, the IDE extension and the Codex
app all follow the active account.

```sh
haryx ai --provider codex add --alias home          # sign in to ChatGPT in the browser
haryx ai --provider codex add --device --alias work # sign in with a device code (SSH, no browser here)
haryx ai --provider codex add-key --alias api       # an OpenAI API key (asks for it, or '-' reads stdin)
haryx ai --provider codex import                    # save the sign-in Codex uses now
haryx ai --provider codex list                      # accounts, with 5-hour and weekly limits
haryx ai --provider codex switch work               # the account a plain `codex` uses
haryx ai --provider codex run home -- --model gpt-5-codex # switch, then start codex here
haryx ai --provider codex sessions --limit 5        # recent sessions, their account, limit reached
haryx ai --provider codex handoff <session-id> work # switch, then `codex resume <session-id>`
haryx ai --provider codex usage --by model --since 7d # tokens and estimated API cost
haryx ai --provider codex auto on --threshold 95    # auto-switch at 50–100% used (off until you turn it on)
haryx ai --provider codex repair                    # put the active account back (see below)
haryx ai --provider codex doctor                    # Codex installed, and how it stores its sign-in
haryx ai --provider codex alias 2 work              # rename (--unset clears the name)
haryx ai --provider codex remove work               # HaryX's copy only; the live sign-in stays
```

- **Adding never signs you out.** `add` runs `codex login` in an empty staging folder, so the
  sign-in Codex uses now is left alone while you add another. `add --again <account>` signs an
  account that was signed out in again; it keeps its number and name. `import` saves the account
  Codex is signed in to now (you signed in with `codex login` yourself before HaryX knew of it).
- **Switching** saves the tokens Codex rotated for the outgoing account first, then installs the
  new one. Sessions already running keep the account they started with: HaryX warns when Codex is
  running, and new sessions use the new account.
- **Repair.** A Codex session that was running during a switch can write its old account's
  refreshed sign-in back. HaryX notices (on every `list`, and within seconds while an app is
  open, which watches Codex's sign-in), keeps those tokens for that account, puts the active
  account back and tells you to restart that session. A sign-in HaryX doesn't know is never
  overwritten: the apps show a banner with **Save as New Account**.
- **Limits.** The active account's 5-hour and weekly readings come from Codex's own session log;
  the others' from OpenAI's usage service, which HaryX reaches with each account's saved sign-in.
  An account whose saved sign-in was revoked shows **Signed out**, with **Sign In Again**. Alerts
  work as for Claude: the 80% and 95% levels, "may run out early", a window's reset and an account
  that was signed out, each under the same notification switches.
- **Auto-switch** is off until you turn it on (`auto on`, or Codex's switch on the **Auto-switch**
  page). When the active account's 5-hour or weekly window reaches the threshold (95% by
  default), HaryX switches to the signed-in ChatGPT account with the most left. API keys join only
  with `auto --api-keys on`, and only when every ChatGPT account is spent, because they cost money.
  `run` without an account lets auto-switch pick.
- **Sessions and handoff.** `sessions` lists recent Codex sessions with the account that ran them
  and whether they hit a limit. In the apps, **Sessions** (and an account's **Recent sessions** in its
  side panel) marks those with **Limit reached**; **Continue on Another Account** switches and resumes the session in a
  terminal.
- **Usage history** is read from Codex's session logs and stays on this machine. The cost is an
  estimate at OpenAI's API prices: ChatGPT plans are not billed per token. Sessions from before
  HaryX knew an account show as an unknown account.
- **Sync.** With sync on, Codex accounts travel between your machines end-to-end encrypted, ChatGPT
  sign-ins included, as setup tokens do. A ChatGPT sign-in changes every time it refreshes and the
  old copy stops working, so only one of your machines refreshes each account and passes the new
  sign-in on; a machine that receives a newer sign-in for its active account installs it into
  Codex once no `codex` is running there. Signing an account in again on one machine fixes it on
  all of them. **Known limit:** two machines both running Codex on the **same** account at the
  same time each refresh it themselves, and one of them is signed out (within about 8 days). Use
  one account per machine at a time, or **Sign In Again** when it happens.
- **Where Codex keeps the sign-in.** HaryX follows Codex's `cli_auth_credentials_store` setting:
  `file` (`~/.codex/auth.json`, the default), `keyring` (the system keyring: Keychain on macOS,
  Credential Manager on Windows; or Codex's encrypted `secrets/codex_auth.age` file) and `auto`.
  `ephemeral` keeps no sign-in to switch, so HaryX refuses it; set it to one of the others in
  `~/.codex/config.toml`. `CODEX_HOME` is honoured.
- In the apps, Codex accounts are a section of **Accounts**, **Usage** and **Sessions** (pick
  **Codex** in the filter to see only them): account cards with **Switch**, **Run…**, **Rename…**,
  **Remove…** and **Continue a Session Here…**. **Add Account** has **Sign In with ChatGPT…**,
  **Sign In with a Device Code…**, **Add OpenAI API Key…** and **Save Codex's Current Sign-In**.
  Codex's rules are on **Auto-switch**. The menu bar panel (tray flyout on Windows) has a Codex row
  with the active account's limits.

### Grok, GitHub Copilot and Zed accounts

HaryX keeps accounts for xAI's Grok Build (`grok`), GitHub Copilot CLI (`copilot`) and the Zed
editor. Each of these tools has one sign-in at a time; HaryX saves each account's sign-in and
puts the one you pick in its place, so a plain `grok`, `copilot` or Zed uses it. The commands are
the same for all three (`<id>` is `grok`, `copilot` or `zed`):

```sh
haryx ai --provider grok add --alias home         # runs `grok login` here; sign in in the browser
haryx ai --provider grok add-key --alias api      # an xAI API key (asks for it, or '-' reads stdin)
haryx ai --provider copilot add --alias work      # runs `copilot login` here; GitHub opens in the browser
haryx ai --provider zed add --alias me            # opens Zed: sign in in Zed, then come back
haryx ai --provider <id> list                     # accounts, with usage for Grok and Copilot
haryx ai --provider <id> switch work              # the account the tool uses from now on
haryx ai --provider zed switch me --reopen        # quit Zed, switch, open it again
haryx ai --provider <id> login 2                  # sign account 2 in again (the same account)
haryx ai --provider <id> alias 2 work             # rename (--unset clears the name)
haryx ai --provider <id> remove work              # forget the account on this machine
haryx ai --provider grok auto on --threshold 90   # auto-switch at 50–100% used (Grok and Copilot)
```

- **Adding.** HaryX saves the sign-in in use first, then lets the tool sign in as it always does:
  `grok login` and `copilot login` run in your terminal; for Zed, HaryX opens Zed and waits up to
  10 minutes while you sign in there. Cancel, or let it time out, and the account you had is put
  back. HaryX never runs a tool's sign-out. `add-key` takes a Grok API key only from its prompt or
  from stdin (`-`), never on the command line, so it stays out of your shell history.
- **Switching.** Zed reads its sign-in only when it starts, so a switch with Zed open stops with
  "Zed is running"; add `--reopen` to quit it and open it again on the new account. In the apps,
  Switch asks **Quit Zed to switch?** first. Grok notices the new sign-in by itself. Copilot
  sessions already running keep the old account until you restart them; HaryX warns when one runs.
- **Removing** forgets the account on this machine only. With sync on, `remove work --everywhere`
  (**Remove from all machines** in the apps) also removes it from your other machines when they next
  sync; see [Sync between machines](#7-sync-between-machines-optional). Copilot's GitHub tokens do not expire: to revoke one,
  sign out in Copilot or revoke it in your GitHub settings.
- **Usage.** Grok: the credits used this month (or week, for a weekly plan). Copilot: premium
  requests used this month. Zed: none. HaryX never contacts Zed's servers, so Zed accounts show
  their user id and no plan. A Grok API key bills per token and has no reading.
- **Auto-switch** (Grok and Copilot) is off until you turn it on (`auto on`, or the provider's
  switch on the **Auto-switch** page). When the active account reaches the threshold (95% by
  default, 50–100), HaryX switches to the account with the most left. A background check runs
  every 5 minutes. `auto off` turns it off.
- **Copilot and the environment.** `COPILOT_GITHUB_TOKEN`, `GH_TOKEN` and `GITHUB_TOKEN` win over
  the saved sign-in, so with one of them set, a switch does not change the account Copilot uses.
  `haryx ai doctor` warns when one is set.
- **Copilot with several users.** Copilot can keep more than one signed-in user (`/user`). HaryX
  keeps one, so `add` and `switch` refuse while Copilot lists several; sign the others out in
  Copilot first.
- **Copilot on Windows** switches only the sign-in kept in Copilot's `config.json` (plain text,
  used when Copilot has no credential store or `storeTokenPlaintext` is set). A sign-in in Windows
  Credential Manager is not switched yet.
- **Sync.** With sync on, these accounts travel between your machines end-to-end encrypted. A
  sign-in that arrives for the active account goes live once the tool is closed. **Known limit:**
  using the same Grok account on two machines at once can sign one of them out, as with Codex. Use
  one account per machine at a time, or `login` it again when it happens.
- Only Zed's default server (`https://zed.dev`) is supported. `GROK_HOME`, `GROK_AUTH_PATH` and
  `COPILOT_HOME` are honoured.

### Kiro accounts

One Kiro account is the Kiro IDE's sign-in and kiro-cli's together, so a switch moves both. The
commands are the ones above, with `kiro` as `<id>`:

```sh
haryx ai --provider kiro add --alias work         # opens Kiro: sign in in Kiro, then come back
haryx ai --provider kiro switch work --reopen     # quit Kiro, switch, open it again
haryx ai --provider kiro auto on                  # auto-switch at 50–100% used
```

- **Adding** works as for Zed: HaryX opens Kiro and waits up to 10 minutes while you sign in
  there. Social (Google, GitHub), Builder ID and IAM Identity Center sign-ins are read.
- **Switching.** Kiro reads its sign-in when it starts, so it must be closed: `--reopen` quits it
  and opens it again, and the apps ask **Quit Kiro to switch?**. kiro-cli follows the same account;
  where kiro-cli is not installed, its part waits in the saved account.
- **Usage.** The credits used this month and the plan, read from Kiro's service with the account's
  own sign-in (which is also how HaryX learns the account's email).
- **Auto-switch** works as for Grok and Copilot, except that it never quits an open Kiro: it says
  once which account it would move to, and switches after you close Kiro.
- **The environment.** `KIRO_API_KEY` wins over the saved sign-in; `haryx ai doctor` warns.
- **Cursor** is not supported: it binds each session to a hardware device key and deletes the old
  key on every sign-in, so a saved account cannot be put back.
- In the apps, each is a section of **Accounts**, **Usage** and (Grok, Copilot) **Auto-switch**,
  with **Add Account** items for the tool's sign-in (and a Grok API key). The menu bar panel (tray
  flyout on Windows) has a row for each; on macOS the desktop widget also shows Grok's and Copilot's
  monthly usage.

### Teams: share token accounts

A team admin shares **setup-token** or **API-key** accounts with members. Browser logins are never
shared. Tokens are encrypted end to end to each member's sync key, so the server holds ciphertext
only. Sync must be on first (`haryx sync unlock`).

```sh
haryx team create Studio --label Hai           # create a team; you are its admin
haryx team invite --email an@example.com       # invite by email (no --email: a code link)
haryx team join <code|link> --label An         # a member joins
haryx team approve An                          # the admin approves (compare fingerprints first)
haryx team share work@example.com --to An      # share (no --to: the whole team)
haryx team unshare work@example.com            # stop sharing
haryx team rotate work@example.com             # send a new token to everyone holding it
```

- A shared account shows on each of the member's machines as a read-only slot marked
  "Shared by <name> · <team>", and leaves on the next sync once unshared or when the member is
  removed.
- All machines in a team share one usage poll schedule per shared account, so a team doesn't
  multiply usage requests or 429s.
- In the apps: the **Team** pane (first under HaryX) and **Share** on a token account. On the web:
  the **Team** page for members, invites and shared accounts, and the join page
  `/platform/join/<code>`. The web never handles tokens.
- **Shared accounts** lists each account by its alias (else its email) and kind. Admins see every
  shared account and who holds it; a member sees the accounts they hold. On the web the names show
  once you unlock sync (they are sealed to the team key, which your sync key opens) and hide again
  when it locks. An account an admin shared with an older HaryX reads "An account shared before this
  version" until that admin's app syncs once with this version. Removing a member or leaving names
  the accounts that go.
- `haryx team show` lists the shares you hold as a member too, not only an admin's.

### Second brain

An Obsidian vault kept in a private GitHub repository and synced both ways on every machine that
runs HaryX. Obsidian, your AI agents and edits on github.com all write to it; HaryX does the
syncing, every two minutes in the background, whether Obsidian and the app are open or not.

```sh
haryx brain init "~/Documents/Personal Vault" --repo you/second-brain   # you choose the folder
haryx brain status                 # state, last sync, conflicts, sign-in, Obsidian
haryx brain sync                   # sync now
haryx brain open                   # open the vault in Obsidian
haryx brain pause                  # stop syncing (resume: haryx brain resume)
haryx brain schedule off           # no background sync (on: every 2 minutes)
haryx brain agents on              # tell installed AI agents where the vault is
haryx brain doctor                 # git, git-lfs, sign-in, remote, Obsidian
haryx brain move <folder>          # use another folder: an empty one, or a copy of the vault
haryx brain disconnect             # stop syncing on this machine; your notes stay
haryx brain notion connect --token - --root <link>   # keep the vault and a Notion page in step
```

- **The folder is always yours to choose.** `init` turns a folder of notes into the repository and
  pushes it, or clones into an empty or new folder. A folder that is already another git repository
  is refused. Attachments (images, PDFs, recordings) go to Git LFS; Obsidian's per-device layout
  and trash are not synced.
- **Other machines.** The repository name reaches your other machines through HaryX sync; run
  `haryx brain init <folder>` there (no `--repo` needed), choosing the folder again since folders
  differ per machine.
- **Sign-in to GitHub.** git asks HaryX, which answers with the first way in that works: the
  GitHub account linked to your WeCoAp sign-in (`haryx brain auth --wecoap`), the `gh` CLI's
  login, or a fine-grained token you paste (`echo "$TOKEN" | haryx brain auth --token -`), which
  reaches your other machines end-to-end encrypted. Use a token limited to the vault repository
  with Contents read and write; on a lost machine, revoke it on GitHub. Your global git
  credentials are not used for the vault, and not changed.
- **Conflicts.** A note changed on two machines at once gets Git's conflict markers
  (`<<<<<<<` … `>>>>>>>`) on the machine that synced second. That machine keeps committing your
  other edits but holds its pushes until the markers are gone, so the other machines never see
  them. Edit the note, remove the markers, and the next sync sends everything. An attachment
  changed on both sides keeps the other machine's copy under its name and saves yours beside it as
  `<name> (conflict <machine> <date>).<ext>`.
- **Files GitHub refuses.** A file over 100 MB (2 GB for the types kept in Git LFS) stays on this
  machine and the rest syncs; `*.partial` files are never synced. If such a file is already in a
  commit that was not pushed, nothing can be pushed: the error names it and gives the command to run
  in the vault (`git reset origin/main`), which keeps your files as they are. When syncs keep
  failing, the background sync waits up to 15 minutes between tries; sync now to try at once.
- **AI agents.** `init` links a `second-brain` skill into every installed agent (Claude Code,
  Codex, Gemini CLI, …). It tells them to find the vault with `haryx brain status --json`, write
  new notes where the vault's own conventions say (its index note and `_templates/`, else
  `inbox/`), put attachments in `attachments/`, and never commit or touch `.obsidian/`. Cloud
  agents read the same rules from `AGENTS.md` at the root of the vault. Each sync brings the skill
  up to this HaryX's text.
- **Workflows.** Steps your agents follow in the vault, each a skill in
  `_workflows/<name>/SKILL.md` (only that file; a name of lowercase letters, digits and dashes,
  matching `name:` in the file). `haryx brain workflow add reading-synthesis` writes the built-in
  one: when you paste an article or a link and say "save this", the agent decides whether it is
  worth keeping, says what problem it addresses, what it adds to your notes and what it contradicts,
  links the knowledge notes it touches and writes one source note; "synthesize this week" merges
  several sources into knowledge notes, editing them only once you agree. A workflow reaches this
  machine's agents only after `haryx brain workflow apply <name>`, which shows the text first; a
  later change to it (another machine, github.com, an agent) is listed as changed and waits until
  you apply it again on each machine (`haryx brain workflow diff <name>` shows what changed).
  `remove <name>` takes it from this machine's agents; `remove <name> --delete` deletes it from the
  vault, and every machine drops it at its next sync. `_workflows/` is never sent to Notion.
  `haryx brain workflow generate --provider claude --name podcast-actions "For each podcast I
  paste, list three actions and link the concepts they touch"` drafts one with Claude Code or Codex
  (`list` shows which are ready). The agent runs read-only in the vault, learning its folders,
  templates and properties; your notes are sent to its provider. The draft is written to
  `_workflows/` and is not applied until you apply it. If the agent's answer holds no usable
  workflow, it is kept in `generate/last-answer.txt` under HaryX's folder and the message names it.
- **Scheduled workflows.** `haryx brain workflow run weekly-review` runs an applied workflow now;
  `haryx brain workflow schedule weekly-review --provider claude --repeat weekly --day mon --at 08:00`
  runs it by itself (also `--repeat daily --at 08:00`, `--repeat hours --hours 6`, and `--off`).
  The agent runs read-only, as for a draft, and follows the copy approved on this machine; it
  changes no note. HaryX saves its answer as a new note in `inbox/`, named
  `YYYY-MM-DD <workflow> <machine>.md`, and the next sync commits it; you act on it. A scheduled run happens
  in the background sync, so `haryx brain schedule on` must be on; a run missed while the computer
  slept happens at the next sync. The schedule belongs to this machine: set it on one machine
  only, or each will run it. `haryx brain workflow list` shows the next and the last run.
- **Drawings.** Excalidraw drawings (`.excalidraw.md` from Obsidian's Excalidraw plugin, plain
  `.excalidraw` files) never get conflict markers: a drawing changed on two machines keeps both
  copies, like attachments. Agents put new drawings in `drawings/`.
- **Notion.** `echo "$NOTION_TOKEN" | haryx brain notion connect --token - --root <page link>`
  keeps the whole vault and a Notion page (with everything under it) in step, both ways, on each
  sync: the vault's folders are the page's child pages, database rows are notes with their
  properties. Write in Obsidian or in Notion; the other has it after the next sync. HaryX's own
  areas stay in the vault only: `AGENTS.md`, `attachments/` (Notion's files are copied into
  `attachments/notion/`), `drawings/`, dot folders and drawings. Create an internal integration
  with Read, Update and Insert content at notion.so/profile/integrations and share the root page
  with it (••• → Connections). One machine runs the connection (`haryx brain notion run-here` moves
  it); the others get Notion's edits through git. A note edited in Notion and in the vault is merged;
  when the same lines changed, the markers go in the vault and Notion keeps its text until you fix
  them. Deleted notes go to Notion's trash. Notes holding content Markdown cannot (embeds,
  synced blocks) are only copied from Notion, and listed. Connecting when both sides already hold
  notes is fine: the first sync brings them together, and a note with the same name on both sides
  keeps both, the second numbered (`Ideas (2).md`).
- **The Notion token** is kept like other HaryX secrets and reaches your other machines end-to-end
  encrypted. `haryx brain notion disconnect` stops Notion on every machine; notes stay on both
  sides.
- **Don't run the Obsidian Git plugin** in the vault: two programs committing to one folder race
  each other. `haryx brain doctor` warns when it is installed.
- **Linux** has no background installer: `haryx brain schedule on` prints a systemd user timer
  and a crontab line to paste.
- **In the apps**: the **Second brain** page (last under Set up) sets it up in three steps (GitHub sign-in,
  repository, folder) with a folder picker, and **Open in Obsidian** is one click away on the page, in the menu bar panel and
  in the tray flyout. The apps notify about a new conflict, three failed syncs in a row and a lost
  GitHub sign-in, with their own switch in **AI settings**. A **Connections** section connects Notion (paste the token and the page link), shows which machine
  runs it, offers **Run on this Mac** (**this PC**), and **Disconnect…**, which asks first. Its Vault section has **Change
  folder…** and **Disconnect this Mac** (Windows: **this PC**), which asks first and keeps your notes.
  A **Workflows** section lists the vault's workflows with their state on this machine, adds a
  preset, and applies one after showing its text (or, for a changed one, what changed).
  **Create with AI…** drafts one from your description with Claude Code or Codex, shows it, and
  offers Apply, Edit in Obsidian and Discard. An applied workflow has **Run now** and
  **Schedule…** (off, every day, every week or every N hours, with Claude Code or Codex), and shows
  its next and last run.

---

## 10. Troubleshooting

| Symptom | Fix |
|---|---|
| An account says "re-login needed" | `haryx ai login <n>` or **Sign In Again** in the app. Make sure no cswap or other machine holds the same login. |
| "usage unavailable" | Usually brief; click **Refresh** or wait for the next reading. |
| macOS won't open the app | **System Settings › Privacy & Security › Open Anyway**. |
| Windows SmartScreen warning | **More info › Run anyway**, or install with the PowerShell command. |
| No `haryx` command in the terminal | macOS: **App preferences › Terminal command**. Windows: open a new terminal after installing; reinstall HaryX if it is still missing. |
| Sign in or setup token says Claude Code is missing | Click **Install Claude Code**, or run `haryx ai doctor --fix`. |
| The web shows no accounts | Check that you ran `haryx login`, granted the sync consent, ran `haryx sync`, and unlocked with the right passphrase. |
| A Codex account says "Signed out" | **Sign In Again** on its card, or `haryx ai --provider codex add --again <n>`. If two machines ran Codex on it at once, use it on one at a time. |
| Codex went back to the old account after a switch | A session that was running signed it back in. HaryX repairs it; restart that session to use the new account. |
| Codex says the sign-in store is `ephemeral` | Set `cli_auth_credentials_store` to `file`, `keyring` or `auto` in `~/.codex/config.toml`. |
| General check | `haryx ai doctor` |

Full docs: [haryx.wecoap.com/docs](https://haryx.wecoap.com/docs/) and the
[CLI reference](https://haryx.wecoap.com/docs/reference/).
