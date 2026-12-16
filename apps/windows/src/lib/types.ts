// The CLI's --json shapes the UI reads (contracts: packages/contracts/). Every optional field may be
// missing; a newer CLI may add fields.

export interface UsageWindow {
  pct?: number | null;
  resetsAt?: string | null;
  countdown?: string | null;
  clock?: string | null;
  expectedPct?: number | null;
  aheadOfPace?: boolean | null;
  projectedExhaustionAt?: string | null;
  willLastToReset?: boolean | null;
}

export interface Account {
  number: number;
  /** `claude` from CLIs that know other providers; absent from older ones. */
  provider?: "claude" | null;
  email: string;
  organizationName?: string | null;
  organizationUuid?: string | null;
  active: boolean;
  usageStatus: string;
  usage?: { fiveHour?: UsageWindow | null; sevenDay?: UsageWindow | null } | null;
  alias?: string | null;
  /** `haryx group`: the first group, absent when ungrouped. Older CLIs send only this. */
  group?: string | null;
  /** Every group the account is in, in the order added; absent when ungrouped. */
  groups?: string[] | null;
  disabled?: boolean | null;
  threshold?: number | null;
  loginExpiresAt?: string | null;
  plan?: { label?: string | null; expired?: boolean | null } | null;
  /** `setup_token` or `api_key` when the slot holds one; absent for a browser login. */
  credential?: "setup_token" | "api_key" | null;
  usageAgeSeconds?: number | null;
  /** The reading was taken by another of your machines (usage share through HaryX sync). */
  usageFromOtherMachine?: boolean | null;
  /** The name of that machine, when it shared one; older CLIs omit it. */
  usageFetchedOn?: string | null;
  usageError?: string | null;
  /** The slot came from a team (`haryx team share`): its token and email are the admin's to change. */
  shared?: SharedFrom | null;
}

/** `shared` on a `list --json` account. */
export interface SharedFrom {
  teamId: string;
  teamName: string;
  sharedBy: string;
}

/** `rotation` in `list --json`: will the week last, over the accounts auto-switch may use (macOS `Rotation`). */
export interface Rotation {
  accounts: number[];
  unknown: number[];
  headroomPct: number;
  burnPctPerHour: number;
  nextResetAt: string | null;
  runsDryAt: string | null;
  lasts: boolean;
}

export interface AccountList {
  schemaVersion: number;
  activeAccountNumber?: number | null;
  accounts: Account[];
  /** Absent from older CLIs and while no account auto-switch may use has a weekly reading. */
  rotation?: Rotation | null;
}

export interface Session {
  pid: number;
  account: number | null;
  email: string;
  profile: "default" | "session" | string;
  sessionId: string;
  cwd: string;
  startedAt: number;
  kind: string;
  entrypoint: string;
  status: string | null;
}

export interface SessionList {
  sessions: Session[];
  unreadable: number;
}

export interface AutoEvent {
  kind: string;
  ts: string | null;
  summary: string;
  severity: "info" | "notable" | "problem";
  notificationTitle: string | null;
  fromAccount?: number | null;
  /** A check that changed nothing (a poll, or a no-switch with nothing to act on): the log folds it. */
  routine?: boolean;
  /** For a below-threshold no-switch, the reading in words ("week 38%, switches at 50%"). */
  reading?: string | null;
}

export type TerminalId = "windows-terminal" | "pwsh" | "powershell" | "cmd" | "git-bash" | "warp";

export interface Prefs {
  refreshSeconds: number;
  terminal: TerminalId | null;
  /** The shell a Windows Terminal tab runs; null picks the first installed, PowerShell 7 first. */
  shell: TerminalId | null;
  claudeFolder: string | null;
  haryxPath: string | null;
  autoSwitchOnLaunch: boolean;
  /** The app turned live usage on once (it is on by default); a later "off" stays off. */
  liveUsageDefaulted?: boolean;
  autoSwitchDryRun: boolean;
  notifySwitched: boolean;
  notifyUsage: boolean;
  notifyLogin: boolean;
  notifyReset: boolean;
  notifySession: boolean;
  notifyAutoSwitch: boolean;
  notifyBrain: boolean;
  notifyUpdate: boolean;
  trayMascot: boolean;
  /** Claude Desktop per account: card buttons, each account's Desktop with its own taskbar button. */
  desktopPerAccount: boolean;
  /** Mascot choices by identity key (`email|org`); unlisted accounts get a hashed species. */
  mascotStyles: Record<string, MascotStyle>;
  launchAtLogin: boolean;
  theme: Theme;
  updateMode: UpdateMode;
  skippedVersion: string | null;
  lastUpdateCheck: number | null;
  weeklySummary: boolean;
  lastWeeklySummary: number | null;
  /** Sync with the HaryX account when signed in and unlocked. This PC only; never synced. */
  syncEnabled: boolean;
  /** Provider ids hidden from the AI pages and the flyout (synced as `providers.hidden`). */
  providersHidden?: string[];
}

/** The app's look; "system" follows Windows. */
export type Theme = "system" | "light" | "dark";

/** One account's mascot choice (macOS `MascotStyle`); `hue` 0–1, absent = the species' colour. */
export interface MascotStyle {
  species: string;
  hue?: number | null;
}

export type UpdateMode = "automatic" | "notify" | "manual";

/** `haryx upgrade --check --json` (contract: packages/contracts/haryx/upgrade-check.json). */
export interface UpgradeCheck {
  current: string;
  latest: string | null;
  available: boolean;
  published_at: string | null;
  notes: string | null;
  html_url: string | null;
  install: string;
  error: string | null;
}

export type UpdatePhase = "idle" | "checking" | "downloading" | "ready" | "failed";

/** The backend's update state (`updater::snapshot_json`). */
export interface UpdateInfo {
  state: {
    check: UpgradeCheck | null;
    phase: UpdatePhase;
    error: string | null;
    readyVersion: string | null;
    appVersion: string;
  };
  available: string | null;
  mode: UpdateMode;
  skipped: string | null;
  lastCheck: number | null;
}

export interface Snapshot {
  accounts: AccountList | null;
  error: string | null;
  sessions: SessionList;
  prefs: Prefs;
  auto: { running: boolean; log: AutoEvent[] };
  terminals: { id: TerminalId; title: string }[];
  cliPath: string | null;
  storeRoot: string | null;
  platform: string;
  update: UpdateInfo;
  /** An accounts fetch is running (older backends leave it out). */
  refreshing?: boolean;
}

/** Which haryx a new terminal runs (backend `terminal_path::terminal_command`). */
export interface TerminalCommand {
  /** The haryx.exe bundled with the app; null when this build has none. */
  bundled: string | null;
  /** The haryx a new terminal finds first on PATH; null when none. */
  runs: string | null;
  /** `runs` is the bundled copy. */
  ours: boolean;
}

/** A folder whose plain `haryx run` uses an account (`haryx map`; backend `models::Mapping`). */
export interface Mapping {
  path: string;
  email: string;
  organizationUuid: string;
}

export type Job =
  | { kind: "shell" }
  | { kind: "claude" }
  | { kind: "run-as"; slot: number }
  /** `haryx ai --provider gemini run <slot>`: Gemini CLI as that account in this terminal only. */
  | { kind: "gemini-run-as"; slot: number }
  | { kind: "run-mapped" }
  | { kind: "login"; slot: number | null }
  | { kind: "continue"; pid: number; to: number | null }
  /** `haryx ai --provider antigravity run <slot>`: Antigravity CLI as that account here only. */
  | { kind: "antigravity-run-as"; slot: number }
  /** `haryx ai --provider codex run <slot>`: switch Codex to that account, then start it here. */
  | { kind: "codex-run-as"; slot: number }
  /** `haryx ai --provider codex add [--device] [--again <slot>]`: the ChatGPT sign-in. */
  | { kind: "codex-add"; again: number | null; device?: boolean }
  /** `haryx ai --provider codex handoff <session> <slot>`: switch, then `codex resume`. */
  | { kind: "codex-handoff"; session: string; slot: number }
  /** `haryx ai --provider grok|copilot|zed|kiro add` (Zed and Kiro with `--reopen`), or `login <again>`. */
  | { kind: "swap-add"; provider: "grok" | "copilot" | "zed" | "kiro"; again: number | null };

/** `haryx ai doctor --json`: whether Claude Code is installed and signed in, and how to fix it. */
export interface ClaudeSetup {
  ready: boolean;
  claude: string | null;
  email: string | null;
  /** The `.claude.json` read for the sign-in; absent from older CLIs. */
  configPath?: string | null;
  installCommand: string;
  /** Claude Desktop, where installed; absent from older CLIs. Never a problem on its own. */
  desktop?: string | null;
  /** Anthropic's Claude Desktop download page. */
  desktopDownload?: string;
  /** First is the one to fix first (signing in needs Claude Code installed). */
  problems: { code: "claude_missing" | "not_signed_in" | string; message: string; fix: string }[];
  /** Other tools' warnings (Copilot: GH_TOKEN and the like win over the saved sign-in); absent from older CLIs. */
  warnings?: { provider: string; message: string }[];
}

/** One in-app sign-in run (`login::View` in the backend). */
export interface LoginView {
  id: number;
  title: string;
  state: "running" | "succeeded" | "failed" | "cancelled";
  message: string | null;
  /** The run's output, escape sequences removed. */
  text: string;
  url: string | null;
  awaitingCode: boolean;
  awaitingAnswer: boolean;
  /** The setup token a `claude setup-token` run printed, read from its raw output. */
  token: string | null;
  /** The tool an install run installs (the install window); null for a sign-in. */
  install: InstallTool | SkillTool | null;
  /** An Antigravity sign-in: the window speaks of Antigravity CLI and its authorization code. */
  antigravity: boolean;
}

/** A tool the install window installs (`install::Tool` in the backend). */
export type SkillTool = { skill:
  | { install: { source: string; names: string[]; agents: string[] } }
  | { update: string } | { remove: string } | { adopt: { name: string; source: string } }
};
export type InstallTool = "claude" | "gemini" | "antigravity";

export interface RunResult {
  ok: boolean;
  status: number;
  stdout: string;
  message: string;
}

// HaryX account and sync (contracts: packages/contracts/haryx/whoami.json, login-events.json,
// sync-status.json, sync-result.json).

export interface HaryxUser {
  id: string;
  email: string;
  provider: "github" | "google" | "apple" | "email" | string;
}

/** `haryx whoami --json` and `haryx logout --json`. */
export interface Whoami {
  signedIn: boolean;
  user: HaryxUser | null;
  /** Absent from an older `haryx` and when signed out. */
  consents?: ConsentState[];
}

export type ConsentPurpose = "sync" | "machines" | "mail_releases";

/** `consents` in whoami.json. */
export interface ConsentState {
  purpose: ConsentPurpose;
  granted: boolean;
  version: string | null;
}

export interface ConsentEvent {
  action: "grant" | "withdraw";
  version: string;
  at: string;
  source: "cli" | "macos" | "windows" | "web" | "sso" | string;
}

export interface Consent {
  purpose: ConsentPurpose;
  granted: boolean;
  version: string | null;
  at: string | null;
  history: ConsentEvent[];
}

/** `haryx account consents --json` (contract: consents.json). */
export interface Consents {
  consents: Consent[];
}

export interface HaryxMachine {
  machineId: string;
  name: string;
  os: "macos" | "windows" | "linux" | string;
  version: string;
  lastSeenAt: string;
  isThisMachine: boolean;
  signedIn: boolean;
  /** The machine's Keycloak session id; the web ends that session through the account API. */
  sessionId?: string;
}

/** `haryx account machines --json` (contract: machines.json). */
export interface HaryxMachines {
  machines: HaryxMachine[];
}

/** One (day, account, model) row of a usage sync body. Tokens only. */
export interface UsageSyncDay {
  day: string;
  account: string | null;
  model: string;
  replies: number;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite5m: number;
  cacheWrite1h: number;
}

/** The plaintext of one `usage` sync row, before encryption (contract: usage-sync.json). */
export interface UsageSync {
  schema: number;
  machineId: string;
  month: string;
  updatedAt: string;
  days: UsageSyncDay[];
  quota: { at: number; account: string | null; fiveHourPct: number | null; sevenDayPct: number | null }[];
}

/** One `haryx login --json` line (backend `account::LoginEvent`); `cancelled` is the app's own. */
export type AccountLoginEvent =
  | { event: "browser"; url: string; opened: boolean }
  | { event: "signed_in"; user: HaryxUser }
  | { event: "error"; code: string; message: string }
  | { event: "cancelled" };

/** A Claude account sync knows of that has no login on this PC. */
export interface OtherMachineAccount {
  email: string;
  organizationName?: string | null;
  alias?: string | null;
}

/** A value a newer write replaced. `lost` is null when the losing side had it unset. */
export interface Overwrite {
  at: number;
  kind: string;
  label: string;
  kept: "local" | "remote" | string;
  lost: unknown;
}

/** `haryx sync status --json`: local only, no network. */
export interface SyncStatus {
  signedIn: boolean;
  unlocked: boolean;
  lastSyncAt: string | null;
  otherMachineAccounts: OtherMachineAccount[];
  overwritten: Overwrite[];
}

/** The `{"ok": false, "code", "message"}` failure every account and sync command can print. */
export interface CliFailure {
  ok: false;
  code: string;
  message: string;
}

/** `haryx sync --json`. */
export type SyncResult =
  | {
      ok: true;
      pushed: number;
      pulled: number;
      changed: string[];
      overwritten: Overwrite[];
      otherMachineAccounts: OtherMachineAccount[];
      skipped: unknown[];
    }
  | CliFailure;

/** The backend's sync state (`sync::Syncer::info`). */
export interface SyncInfo {
  running: boolean;
  last: SyncResult | null;
}

/** `haryx ai statusline status|install|uninstall --json` (macOS: `StatuslineStatus`). */
export interface StatuslineStatus {
  installed: boolean;
  /** The Claude Code `settings.json` the statusline lives in. */
  settings: string;
  /** The statusline command there now. */
  command: string | null;
  /** The user's own statusline, which the bridge still shows. */
  previous: string | null;
}

/** One account's row in `haryx ai wake status --json`. */
export interface WakeAccount {
  number: number;
  email: string;
  alias?: string | null;
  on: boolean;
  lastWakeAt?: string | null;
  lastCheckAt?: string | null;
  nextDue?: string | null;
  lastResult?: string | null;
}

export interface WakeEvent {
  at: number;
  account?: string | null;
  result: string;
}

/** `haryx ai wake status --json`. */
export interface WakeStatus {
  accounts: WakeAccount[];
  quietHours?: string | null;
  weeklyCapPct: number;
  agentInstalled: boolean;
  events?: WakeEvent[] | null;
}
