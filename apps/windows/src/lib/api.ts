// Calls into the Rust backend. Every CLI call goes through `haryx` (allowlisted verbs, no shell).

import { invoke } from "@tauri-apps/api/core";
import type { BrainAction } from "./brain";
import type { CiAction } from "./ci";
import type { DesktopRow } from "./desktop";
import type { TeamAction } from "./team";
import type { InstallTool, Job, LoginView, Mapping, Prefs, RunResult, Snapshot, SyncInfo, SyncResult, TerminalCommand, TerminalId, UpdateMode } from "./types";

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  refresh: () => invoke<void>("refresh"),
  haryx: (args: string[], stdin?: string, passphrase?: string) =>
    invoke<RunResult>("haryx", { args, stdin: stdin ?? null, passphrase: passphrase ?? null }),
  json: <T>(args: string[]) => invoke<T>("haryx_json", { args }),
  /** `json` with the haryx bundled with the app, when the one in use is another (older) copy. */
  jsonBundled: <T>(args: string[]) => invoke<T>("haryx_json_bundled", { args }),
  /** `haryx ai --provider codex repair --json` in the backend, which posts its "switched back"
   *  notification and sends the result as `codex-repair`: run before a feed read of Codex. */
  codexRepair: () => invoke<void>("codex_repair"),
  setPrefs: (prefs: Prefs) => invoke<void>("set_prefs", { prefs }),
  autoStart: () => invoke<void>("auto_start"),
  desktopRows: () => invoke<DesktopRow[]>("desktop_rows"),
  autoStop: () => invoke<void>("auto_stop"),
  openTerminal: (job: Job, terminal?: TerminalId | null, folder?: string | null) =>
    invoke<void>("open_terminal", { job, terminal: terminal ?? null, folder: folder ?? null }),
  /** `account` opens Accounts with that slot selected. */
  openDashboard: (pane?: string, account?: number) =>
    invoke<void>("open_dashboard", { pane: pane ?? null, account: account ?? null }),
  mappings: () => invoke<Mapping[]>("mappings"),
  /** Show haryx's data folder or its log file in Explorer. */
  reveal: (what: "store" | "log") => invoke<void>("reveal", { what }),
  /** Which haryx a new terminal runs, and whether it is the bundled copy. */
  terminalCommand: () => invoke<TerminalCommand>("terminal_command"),
  /** Put the bundled haryx's folder first on the user PATH. */
  addToPath: () => invoke<void>("add_to_path"),
  /** Post a test toast. */
  notifyTest: () => invoke<void>("notify_test"),
  hideFlyout: () => invoke<void>("hide_flyout"),
  quit: () => invoke<void>("quit"),
  updateCheck: (refresh: boolean) => invoke<void>("update_check", { refresh }),
  updateDownload: () => invoke<void>("update_download"),
  updateRestart: () => invoke<void>("update_restart"),
  openLink: (url: string) => invoke<void>("open_link", { url }),
  loginStart: (slot: number | null, title: string) => invoke<number>("login_start", { slot, title }),
  /** Sign Antigravity account `num` in with Google in HaryX's sign-in window. */
  antigravityLoginStart: (num: number, title: string) => invoke<number>("antigravity_login_start", { num, title }),
  /** Install a tool in HaryX's install window; a success arrives everywhere as `installed`. */
  installStart: (tool: InstallTool | import("./types").SkillTool) => invoke<number>("install_start", { tool }),
  loginGet: (id: number) => invoke<LoginView | null>("login_get", { id }),
  loginSend: (id: number, line: string) => invoke<void>("login_send", { id, line }),
  loginCancel: (id: number) => invoke<void>("login_cancel", { id }),
  loginOpen: (id: number) => invoke<void>("login_open", { id }),
  /** `claude setup-token` for the Add Setup Token dialog; its updates arrive as `setup-token`. */
  setupTokenStart: () => invoke<number>("setup_token_start"),
  loginDispose: (id: number) => invoke<void>("login_dispose", { id }),
  /** Return alone, for Claude Code's "Press Enter to retry". */
  loginEnter: (id: number) => invoke<void>("login_enter", { id }),
  /** HaryX sign-in; its events arrive as `account-login`. */
  accountLoginStart: () => invoke<void>("account_login_start"),
  accountLoginCancel: () => invoke<void>("account_login_cancel"),
  accountLoginOpen: () => invoke<void>("account_login_open"),
  syncNow: () => invoke<SyncResult | null>("sync_now"),
  /** Sync now if sync is on and this PC is signed in and unlocked; null when skipped. */
  syncAfterChange: () => invoke<SyncResult | null>("sync_after_change"),
  syncInfo: () => invoke<SyncInfo>("sync_info"),
  /** One `haryx team` command, built and checked in the backend (`team.rs`): its JSON, or a failure. */
  team: (action: TeamAction) => invoke<unknown>("team", { action }),
  /** One `haryx ai ci` command, built and checked in the backend (`ci.rs`): its JSON, or `{ok: false, code, message}`. */
  ci: (action: CiAction) => invoke<unknown>("ci", { action }),
  /** One `haryx brain` command, built and checked in the backend (`brain.rs`): its JSON; a failure rejects with its message. */
  brain: (action: BrainAction) => invoke<unknown>("brain", { action }),
  /** Show the vault folder, or one of its notes selected, in Explorer. */
  brainReveal: (note?: string) => invoke<void>("brain_reveal", { note: note ?? null }),
  /** Open one vault note in Obsidian (`obsidian://open?path=…`). */
  brainOpenNote: (note: string) => invoke<void>("brain_open_note", { note }),
  /** Kills the running `workflow generate`'s CLI process. */
  brainGenerateCancel: () => invoke<void>("brain_generate_cancel"),
  /** Kills the running `workflow run`'s CLI process; no note is saved. */
  brainWorkflowRunCancel: () => invoke<void>("brain_workflow_run_cancel"),
  brainOpenRepo: () => invoke<void>("brain_open_repo"),
  updateSet: (opts: { mode?: UpdateMode; skip?: string }) =>
    invoke<void>("update_set", { mode: opts.mode ?? null, skip: opts.skip ?? null }),
};
