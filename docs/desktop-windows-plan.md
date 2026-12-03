# Claude Desktop per account on Windows — plan

Status: **built, experimental, off by default** (setting "Claude Desktop per account" in AI
settings). Not proven: the 2026-12-02 hand test (`docs/windows-app-plan.md`, Desktop 6.28899.6,
MSIX, launched through the `claude-desktop.exe` alias) found that Desktop for Windows keeps its
sign-in outside `--user-data-dir`, so a second folder opened already signed in as the first. This
build launches the way `claude-multi-account` does (the real `claude.exe` by path, with its own
`--disk-cache-dir`), which that test did not try. The owner chose to build it anyway (2026-12-03);
the hardware checklist below decides whether it ships on, stays experimental, or is removed.

Source studied: [GiovanniTrevisan/claude-multi-account](https://github.com/GiovanniTrevisan/claude-multi-account)
(MIT, C# .NET Framework 4.8, Windows 10/11). It runs a second Claude Desktop ("Claude Work") next to
the normal one, with its own login and its own taskbar button.

## Owner decisions (2026-12-03)

1. **Side by side.** Open Desktop adds that account's window next to any already open. HaryX never
   quits Desktop on Windows.
2. **Own taskbar button per account in the first version** (window stamping, as the repo does).
3. **Both installs:** Microsoft Store (MSIX) and the direct-download installer.
4. **Owner tests on a real Windows PC** before release, with the checklist at the end.

## What the repo shows

1. **One flag isolates an account.** `claude.exe --user-data-dir=<dir>` gives that instance its own
   login, cookies, history and cache. Same flag as our macOS launcher
   (`apps/macos/Sources/HaryXCore/ClaudeDesktop.swift`), so the `haryx ai desktop` folders
   (`<store>/desktop/<accountUuid>/`) work unchanged. The CLI side is already cross-platform.
2. **Instances run side by side.** Electron's single-instance lock is per user-data-dir. Opening
   account B while A runs starts a second instance; opening A again focuses A's window.
3. **Finding claude.exe (Store).** The MSIX build lives in a versioned folder under
   `C:\Program Files\WindowsApps`. The repo resolves it with
   `Get-AppxPackage -Name Claude | Select -First 1` + `InstallLocation\app\claude.exe`, caches the
   path, and re-resolves when the cached file is gone (a Claude update changes the folder).
4. **Which instance owns a folder.** It reads each `claude.exe` command line and matches
   `--user-data-dir`. Helper processes carry `--type=`; the main process does not.
5. **Taskbar grouping.** All instances share the MSIX AppUserModelID, so they stack on one taskbar
   button. Patching the package is impossible: Store files are EFS-encrypted ("Protected App"). The
   repo stamps each window from outside instead: `SHGetPropertyStoreForWindow` →
   `PKEY_AppUserModel_ID`, `RelaunchCommand`, `RelaunchDisplayNameResource`,
   `RelaunchIconResource`, plus `WM_SETICON` for the window icon. A watcher re-stamps new windows
   until that instance exits. The AUMID is registered under
   `HKCU\Software\Classes\AppUserModelId\<aumid>` (name + icon) so toasts carry it too.

## Not taken from the repo

- Separate launcher exe, installer, Start-menu/desktop shortcuts: HaryX is the launcher and already
  runs in the tray.
- Registering each AppUserModelID under `HKCU\Software\Classes\AppUserModelId`: only toasts use it.
  Left out until check 5 shows Desktop's toasts need it.
- A cached `claude.exe` path: the lookup runs on each Open (one PowerShell call for the Store
  build), so a Claude update never leaves a stale path.

## What was built

### CLI (`cli/`)

- `haryx ai desktop open <account>` works on Windows (`commands/desktop_open_windows.rs`): finds
  `%LOCALAPPDATA%\AnthropicClaude\claude.exe` (direct download) first, then the Store package's
  `app\claude.exe` (`Get-AppxPackage -Name Claude`), and starts it detached with
  `--user-data-dir=<store>\desktop\<uuid>` and `--disk-cache-dir=<store>\desktop\<uuid>.cache`.
  Side by side: a Desktop on another folder is left alone; `--relaunch` is ignored. Opening a folder
  that already runs repeats the launch, which Electron hands to that Desktop (it shows its window).
- Running Desktops are read from `Win32_Process` command lines (`Get-CimInstance`), split as
  `CommandLineToArgvW` does; folders compare case-insensitively. Helpers (`--type=`) count for the
  PIDs but not as a running Desktop.
- `haryx ai desktop status --json` gains `processIds` per account (macOS and Windows): PIDs of the
  Desktop processes on that folder, `null` when they could not be read. The Windows app maps
  windows to accounts with it.
- macOS code moved, unchanged, to `commands/desktop_open_macos.rs`; the shared flow is in
  `commands/desktop_open.rs`.

### Windows app (`apps/windows/`)

- Setting `desktopPerAccount` (off by default), synced as `windows.desktopPerAccount`; AI settings
  pane, "Claude Desktop" section. No "Ask before quitting" switch: Windows never quits Desktop.
- Account cards and the right-click menu: Set Up Desktop / Open Desktop / Show Desktop (running),
  hidden for a mismatched folder or an account with no UUID (`src/lib/desktop.ts`). They run
  `haryx ai desktop open <number>`.
- `src-tauri/src/desktop.rs`: a 2 s loop, idle while the setting is off. It snapshots `claude.exe`
  PIDs (ToolHelp, no PowerShell) and rereads `haryx ai desktop status --json` when they change or
  every 30 s. For each account whose Desktop runs it stamps that process's visible, unowned
  windows via `SHGetPropertyStoreForWindow`: `AppUserModel.ID` = `HaryX.ClaudeDesktop.<uuid>`,
  relaunch command `"<HaryX.exe>" --desktop "<email>"`, relaunch name `Claude · <account>`, and the
  account's mascot as icon (`<config>\desktop-icons\*.ico`, also sent with `WM_SETICON`). Desktops
  opened outside HaryX are left alone.
- `--desktop <email>`: a pinned button starts HaryX (or hands the arguments to the running HaryX
  through the single-instance plugin), which runs `haryx ai desktop open`; a failure is a
  notification.

### macOS app (`apps/macos/`)

No change. macOS keeps quit-first, because LaunchServices runs one copy of Claude.app.

## Tests

- CLI: command-line splitting, process-line parsing, install lookup order, folder matching (run on
  every host; the Windows module is compiled into macOS/Linux tests too).
- Windows app: status contract, relaunch arguments, AppUserModelID, `.ico` layout, icon caching
  (Rust); card button state (Vitest). The Win32 stamping code is type-checked for
  `x86_64-pc-windows-msvc`; CI's `windows-app` job builds it.

## Hardware checklist (owner, on Windows, before release)

For the Store build and then the direct-download build:

1. Set Up Desktop on account A: Desktop opens empty, sign in, `haryx ai desktop status` shows A
   signed in (`lastKnownAccountUuid` matches). The 2026-12-02 test found browser sign-in does not
   return to a Desktop on its own folder; a login code worked. Note which one works here.
2. Open Desktop on B while A is open: second window, signs in as B; both stay signed in after
   quitting and reopening each.
3. Desktop writes into `%APPDATA%\haryx\desktop\<uuid>\` (not redirected by MSIX virtualisation)
   and the cache stays inside it.
4. Sign-in link while A is open and B is signing in: the browser callback lands in B's window. If
   it lands in A, note it: the plan then says "sign in one account at a time".
5. Taskbar: A and B each have their own button, icon and name; pin B, close it, click the pin:
   B reopens as B. Toasts from B show B's name.
6. Direct-download build: `%LOCALAPPDATA%\AnthropicClaude\claude.exe --user-data-dir=…` reaches
   the real app with the flag.
7. After a Claude update: Open Desktop still works.

If check 2 fails (B opens signed in as A), Desktop for Windows still keeps one sign-in for all
folders even when launched this way: remove the feature, or keep it only for the taskbar split.

### Hand test 2026-12-03: HaryX crashes after Open Desktop

HaryX 0.3.8 (this branch), Windows 11 Pro 10.0.26300, Claude Desktop 18.19841.1 (Store, x64), one
account folder. Symptom: after Open Desktop, the HaryX app keeps crashing.

**Evidence.** The Windows Application log has four Application Error (1000) events for `HaryX.exe`
0.3.8, all with the same signature:

| Time | PID | Report Id |
|---|---|---|
| 22:12:26 | 0x3D00 | 6d89383a-191c-4567-8453-78c252527d3b |
| 22:13:01 | 0x4EC0 | 064feb8e-3e55-4584-9590-469f706c50d8 |
| 22:14:24 | 0x53B0 | e9603b63-71cc-42e4-a349-3c033e24009b |
| 22:14:28 | 0x40D4 | 71bfe266-f7f3-4be1-b6e9-54a2c5b2229c |

The signature: faulting module `ntdll.dll` 10.0.26100.9974, exception `0xc0000374` (heap
corruption), offset `0x112fc5`. Full dumps are in `%LOCALAPPDATA%\CrashDumps\HaryX.exe.<pid>.dmp`
(15616, 20160, 21424, 16596). HaryX writes no log of its own at these times (`haryx.log` is the
CLI's log, and its last entry is 21:53).

Each crash comes 2–4 s after a Claude Desktop window turns visible. The account folder's
`logs\main.log` shows the window at 22:12:25, then `second-instance … shown` at 22:12:59 and
22:14:22. The stamper loop in `desktop.rs` runs every 2 s (`TICK`), and its first job on a new
visible Desktop window is to stamp it. Desktop itself stays up: its main process, started
22:12:23, kept running throughout. The `stamped` map lives in memory only, so every restarted
HaryX stamps the same window again and crashes again.

**Cause.** In `taskbar::Stamper::apply` (`apps/windows/src-tauri/src/desktop.rs`):

```rust
let mut wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
store.SetValue(key, &lpwstr(&mut wide))?;
```

`lpwstr` builds a `VT_LPWSTR` `PROPVARIANT` that points into the Rust-owned `wide`. Its doc comment
says the value is "never passed to `PropVariantClear`". But in `windows` 0.62 (the version in
`Cargo.lock`), `windows::Win32::System::Com::StructuredStorage::PROPVARIANT` implements `Drop`,
and that drop clears the value. The temporary drops at the end of the `SetValue` statement, which
frees `wide`'s buffer through `CoTaskMemFree`. Then `wide` frees it again when the loop iteration
ends. Rust's allocator and `CoTaskMemFree` both use the process heap, so the heap manager catches
the double free and stops the process with `0xc0000374`. This runs four times per window, once
per AppUserModel key.

**Fix (not applied yet).** Give the property store a value it is allowed to free. Either wrap the
borrowed value in `ManuallyDrop` (`let v = ManuallyDrop::new(lpwstr(&mut wide));
store.SetValue(key, &*v)?;`), or allocate the string with `CoTaskMemAlloc` and let the
`PROPVARIANT` own it. Unit tests don't reach this code (it only runs against a live window), so
the check is a hand test: Open Desktop, and HaryX stays up while the Desktop window gets its
account's taskbar button and icon.

Not affected: the CLI (`haryx ai desktop open` launches Desktop, and the stamping lives only in
the Windows app); the macOS app (no window stamping; the feature works there through
LaunchServices).

Correction to check 3 above: the account folders are under `%LOCALAPPDATA%\haryx\desktop\<uuid>\`,
not `%APPDATA%`, and the cache is beside each folder (`<uuid>.cache`), not inside it.

## When the checklist passes

- `CLAUDE.md` known exceptions: drop "Claude Desktop per account".
- Turn the "experimental" wording off in the setting's caption and the CHANGELOG entry.
- `docs/roadmap.md`, landing site, `docs/user-guide.vi.md`.
