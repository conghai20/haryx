# HaryX — working rules

## Rule: every change lands on every platform

HaryX ships on three surfaces, and a change to one is a change to all of them, in the same change
set. It is never "macOS now, Windows later".

| Surface | Where | Checks |
|---|---|---|
| `haryx` CLI (macOS, Linux, Windows) | `cli/` | `cargo fmt --check`, `cargo clippy`, `cargo test` |
| macOS app (SwiftUI) | `apps/macos/` | `swift build`, `swift test` |
| Windows app (Tauri 2 + Svelte) | `apps/windows/` | `npm run check`, `npm test`, `cargo test` in `apps/windows/src-tauri` |

This applies to behavior, settings, layout and navigation, copy, notifications, and fixes. A
setting that moves to another pane on one app moves on the other. A fix in the CLI is checked
against how each app calls it.

**Why:** the Windows app was added after the macOS one, and changes kept going into macOS
alone. The Windows app then had no Theme setting, a settings layout that no longer matched, and a
tray-mascot preference with no switch to turn it on.

### Before reporting a change done

List each of the three surfaces with what changed there, or with the reason it doesn't apply.
"Not applicable" needs a reason a reader can check, such as "the CLI has no UI". "Not done yet"
is not a reason; it means the task is still open.

### Allowed exceptions

Only when the platform cannot support the feature, or the feature depends on something that has
not been built there yet. Each exception is written down where the next person will find it:

- in `CHANGELOG.md`, on the entry for the change ("macOS only: …, because …");
- in `docs/roadmap.md` if the gap is meant to close later.

Known exceptions today:

- **Claude Desktop per account** is experimental and off by default on Windows. A hand test
  (Desktop 6.28899.6, 2026-12-02; `docs/windows-app-plan.md`) found Desktop for Windows keeps one
  sign-in for all `--user-data-dir` folders; the Windows build launches Desktop differently and
  waits on the hardware checklist in `docs/desktop-windows-plan.md`. Windows opens each account's
  Desktop side by side, so it has no "Ask before quitting Claude Desktop" switch.
- **Menu bar % reading** is macOS-only; the Windows tray icon has no text.
- **Desktop widget** is macOS-only. The Windows 11 Widgets board takes widgets only from packaged
  (MSIX) Windows App SDK apps; the Windows app is an unpackaged Tauri/NSIS install.

## Rule: every release ships its features on the landing site

A release is not done until the landing site (`apps/landing`) shows what it ships. In the same
release, before the tag:

- Add or update each shipped feature on the site: "What it does" (`components/Features.astro`),
  the tools strip (`components/Tools.astro`), the roadmap (`components/Roadmap.astro`, with
  `docs/roadmap.md`), the platform cards and FAQ (`pages/index.astro`, `components/Faq.astro`), and
  the docs pages and user guide (`pages/docs/*`, `docs/user-guide.md`).
- Flip the release flags in `apps/landing/src/lib/providers.ts` (`CODEX_RELEASED`,
  `SWAP_RELEASED`, and any new one) for what this release ships, so nothing shipped still reads
  "coming in the next release".
- When HaryX web's look changes, retake the screenshots in `apps/landing/public/shots/` from the
  preview (`apps/platform/preview.html`).
- Merge that as a `chore`/`docs` PR to main with the release, so Pages deploys it with the
  version.

**Why:** Grok, Copilot and Zed shipped in 0.5.0, but `SWAP_RELEASED` stayed false through 0.5.2,
so the site told visitors they were still coming.

## Installing a rebuilt macOS app

Install from the DMG (`apps/macos/scripts/package-dmg.sh`, then copy its `HaryX.app` into
`/Applications`), never with `apps/macos/scripts/build.sh --install`. That build has no bundled
`haryx` CLI, so `/usr/local/bin/haryx`, which links into it, breaks.
