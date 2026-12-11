# One AI dashboard for every provider — plan

Status: **shipped** in 0.3.13 (2026-12-09, PR #46), tasks 0–7. Seen on screen on macOS (Accounts with
each filter, the menu bar panel, light appearance); not yet seen: Usage, Sessions, Auto-switch, the
side panel, Preferences, dark appearance, and anything on Windows.

Owner's decisions (2026-12-08):

| Question | Decision |
|---|---|
| Accounts page | **Grouped + filter**: one page, one section per provider (each with its own In use card), a filter row All · Claude · Gemini · Antigravity · Codex; providers with no accounts are hidden |
| Other AI pages | Usage, Sessions and Auto-switch each cover **every provider on one page**; no provider tabs anywhere in the AI section. The HaryX section is unchanged |
| Side panel | **Like Claude's** for every provider (mascot, name, plan, usage, switch / rename / sign in again / remove) plus each provider's extras |
| Telling providers apart | A **small round provider logo** at each mascot's bottom-right, everywhere a mascot appears |
| Where provider differences live | **One shared CLI feed**, `haryx ai accounts --json`, that both apps draw from |
| Menu bar panel / tray flyout | **Stacked in-use rows**: one compact row per provider; the open row shows the full tide block and that provider's "Next in line" |
| Claude-only pages (Wake, Folder mappings, Setup profiles, parts of AI settings) | **Shown, marked by provider**: the page header names the providers it covers, from the feed's `supports` |
| Which providers show | Any with accounts, **plus a Preferences on/off switch** per provider |
| Upgrading from the tabbed version | **Automatic**, no action from the user (see Migration) |

## The feed (the contract, written once)

`haryx ai accounts --json` keeps the envelope the provider lists already share:

```
{ schemaVersion: 1,
  providers: [{ id, name, active, autoSwitch: {on, threshold} | null,
                supports: {switch, sessions, autoSwitch, wake, mappings, profiles},
                error: null | {message} }],
  accounts:  [{ id: "codex:1", provider, num, alias, email, label, plan, credential, keyHint,
                active, signedIn, disabled, usageError,
                windows: [{ kind, label, pct, resetsAt, expectedPct, projectedExhaustionAt,
                            willLastToReset, readAt, stale, group? }],
                extras: { … } }] }
```

- One provider failing (its CLI missing, a store unreadable) fills only its `error`.
- `windows` is a list, so a provider with daily or per-model limits fits; the tide reading uses the tightest.
- A provider the app does not know is still shown, with a plain logo and the feed's `name`; its actions
  follow `supports`. Adding a provider is a CLI adapter plus one row in each app's provider table.
- The per-provider commands and their JSON are unchanged.

## How the apps read it

- **Claude** keeps its own path (`AppStore` / the Windows store, `haryx list --json`): its groups,
  rotation, Desktop and setup tokens are richer than the common fields, and it is already polled.
- **Every other provider** comes from one `FeedStore` that polls
  `haryx ai accounts --only <visible non-Claude ids> --json`. The per-provider stores (Codex,
  Gemini, Antigravity) stop listing on their own: the feed hands each its accounts, decoded from
  `extras` with the store's existing model, so alerts, the widget and actions keep working. The
  stores still own the actions (switch, rename, remove, sign in, auto-switch), each followed by a
  feed refresh of that provider. A provider the app has no store for is drawn from the common
  fields only, and its actions run `haryx ai --provider <id> switch|alias|remove N --json`.
- Opening the menu bar panel / tray flyout refreshes only the open provider (`--only <id>`).

## UI spec (both apps)

Within DESIGN.md's Tide Table world; nothing here adds a colour, font or shadow.

**Provider badge.** Every mascot (cards, side panel, menu bar panel / tray flyout rows, Next in
line rows, Usage rows) carries its provider's logo in a circle at the bottom-right: diameter
`max(8, round(size × 0.42))`, the logo at 70% of it, on the system background with a 1.5pt ring
of the surface it sits on so it reads as cut out. Claude's mascots get it too.

**Sidebar.** AI › Monitor: Accounts, Usage, Sessions; Automate: Auto-switch, Wake, Folder
mappings; Set up: Setup profiles, AI settings, Backup & maintenance. No provider tabs anywhere.

**Filter row.** At the top of Accounts, Usage and Sessions (one state shared by the three,
remembered on this machine): a segmented control, "All" then one segment per shown provider with
accounts (logo, name, count). Hidden when only one provider has accounts.

**Accounts.** One section per shown provider with accounts, in provider order, filtered. Section
header: logo (16pt), name (headline), count (secondary), and at the trailing edge the provider's
auto-switch state (when it supports one) and an Add menu with that provider's existing add actions.
A provider whose read failed shows its header with the error as one secondary caption line.
Claude's section is today's Claude content (groups, cards, banners) unchanged. Other providers use
the same card as Claude (same size, mascot + badge, name, plan badge, Display Card figure of the
tightest window with its label, Tide Staff, the other window as the Week Staff line, status line,
action row): the active account first, then by number. The page header keeps one "Add Account"
menu listing every provider's add actions.

**Side panel.** Selecting any card opens the inspector: mascot + badge, name, plan, credential
line, each window as a Usage Bar, then actions per `supports` (Switch when not active, Rename,
Sign In Again when signed out, Remove), then the provider's extras: Codex — the account's recent
sessions (Continue on Another Account) and the key hint for API keys; Antigravity — every model
window (already in `windows`); Gemini — API key hint or Vertex project and location.

**Usage, Sessions, Auto-switch.** One page each, a section per provider in provider order with
the same section header (no Add menu): Usage stacks today's Claude usage, Codex usage, Antigravity
quota and Gemini usage; Sessions stacks Claude's running sessions and Codex's recent sessions;
Auto-switch stacks Claude's settings, Codex's (switch, threshold, API keys as overflow) and
Antigravity's ("Run picks most quota").

**Provider-limited pages.** Wake, Folder mappings and Setup profiles (and any page that is for one
provider) show, under the title, a caption "For Claude" with Claude's logo, from `supports`.

**Preferences › Providers.** One switch per provider, "Show <name>", default on. Synced as
`providers.hidden` (array of ids). Hiding is display-only.

**Menu bar panel / tray flyout.** No tabs. One compact row per shown provider with accounts
(Claude included): the in-use account's mascot + badge (18pt), provider name, account label
(middle-truncated), the tightest window's % in tabular figures and its reset clock. One row is
open at a time; the open row expands into that provider's existing body (Claude: the tide block,
Next in line, footer; Codex: its list; Gemini / Antigravity: their list). The panel header's
Auto-switch switch follows the open provider. The macOS menu bar % follows the open row's in-use
account when it has a reading, else Claude's.

## Migration from the tabbed version

Nothing the CLI stores changes; only app-side state does. Every step is a read-time mapping, so it is
idempotent and safe to run on every launch, and a downgrade still reads what the new version wrote.

| What | Old | New | Downgrade |
|---|---|---|---|
| Saved provider tab: macOS `aiProvider` (UserDefaults), Windows `haryx.aiProvider` (localStorage) | `claude`, `google`, `codex` (and 0.3.11's `gemini`, `antigravity`) | The panel's open row. `google` becomes Antigravity or Gemini, whichever has the account in use (Antigravity first), else Gemini; the new value is written back once | The old apps already read `gemini` and `antigravity` as Google |
| Older `haryx` (a custom CLI path in Preferences / Settings) without `ai accounts` | — | The app retries the feed with the bundled `haryx` when there is one; otherwise a notice asks to update haryx, and the AI pages show what the old per-provider commands give | — |
| Synced app preferences | — | New `providers.hidden` (list of ids, default empty) | Older apps keep keys they do not know (`prefsync` / `AppPrefsSync`) |
| Older app + newer CLI | per-provider commands | unchanged | — |

## Work, in order

0. Codex background server: settle after a switch, `--no-daemon` for HaryX's own sessions, background
   auto-check in the wake agent (approved earlier the same day).
1. CLI feed, fixture `packages/contracts/haryx/accounts-all.json`, tests; `haryx ai --provider claude
   switch|rename|remove N` routed like the other providers.
2. Both apps: provider table, feed store with the older-CLI fallback, saved-tab migration, logo badge.
3. Merged Accounts page and side panel.
4. Usage, Sessions and Auto-switch merged.
5. Provider marks on Claude-only pages; Preferences › Providers shown.
6. Stacked in-use rows in the menu bar panel and the tray flyout.
7. Delete the per-provider panes; DESIGN.md, CHANGELOG, PRODUCT.md, this plan's status.
8. Checks on all three surfaces, screenshots light and dark, finish review.

Defaults: provider order Claude, Gemini, Antigravity, Codex; the menu bar % follows the open row
(Claude the first time); hiding is display-only (auto-switch still runs); opening the panel refreshes
only the open provider, collapsed rows use their last reading.

Out of scope: new providers, the web dashboard (`apps/platform`), HaryX-section pages other than the
Providers switch.
