// Codex CLI accounts (`haryx ai --provider codex …`): the JSON the CLI prints (contracts:
// packages/contracts/haryx/accounts-codex.json, usage-report-codex.json) and the words the panes show
// for it. Pure, so the tests read it without Tauri; the state lives in codex.svelte.ts.

import type { UsageWindow } from "./types";
import type { UsageReport } from "./usage";

/** Every Codex command starts with these words. */
export const CODEX = ["ai", "--provider", "codex"] as const;
/** The event the backend sends with a new `list --json` (its poll) or after a repair. */
export const CODEX_EVENT = "codex-changed";
/** The event with each `repair --json` result the backend's poll gets. */
export const CODEX_REPAIR_EVENT = "codex-repair";

/** One limit window as the CLI prints it: `utilization` is percent used. */
export interface CodexWindow {
  utilization: number | null;
  resetsAt: string | null;
  /** `api` (the usage API) or `log` (Codex's session logs). */
  source: "api" | "log" | null;
  readAt: string | null;
  expectedPct: number | null;
  projectedExhaustionAt: string | null;
  willLastToReset: boolean | null;
}

export interface CodexAccount {
  num: number;
  alias: string | null;
  active: boolean;
  provider: "codex";
  credential: "chatgpt" | "api_key";
  email: string | null;
  /** `plus`, `pro`, `business`, …; null for API keys or when unknown. */
  plan: string | null;
  /** An API key's last four characters. */
  keyHint: string | null;
  /** False after the sign-in's refresh was revoked: "Sign in again" fixes it. */
  signedIn: boolean;
  /** Null for API keys, and when no reading is known yet. */
  usage: { fiveHour: CodexWindow | null; sevenDay: CodexWindow | null } | null;
}

export interface CodexList {
  schemaVersion: number;
  provider: "codex";
  active: number | null;
  accounts: CodexAccount[];
}

/** `switch --json`: the switch, and the CLI's warning when Codex sessions are still running. */
export interface CodexSwitched {
  active: number;
  /** "Codex sessions already running stay on … until restarted." */
  warning: string | null;
  /** The live sign-in was an account HaryX did not know: it was saved as this number. */
  savedNew: number | null;
  /**
   * Codex's shared background server after the switch: `restarted`, `waiting` (restarting it would stop
   * the sessions in `helperSessions`), `failed`; null when it needed nothing, and from older CLIs.
   */
  helper: string | null;
  helperSessions: string[];
}

/** New codex sessions stay on the old account until the background server restarts, which would stop
 * running sessions now: the app asks. */
export function restartHeldBack(s: Pick<CodexSwitched, "helper">): boolean {
  return s.helper === "waiting";
}

/** `restart-server`. */
export const RESTART_SERVER_ARGS = [...CODEX, "restart-server", "--json"];

/** `add-key`, `alias` print this on success. */
export interface CodexSaved {
  schemaVersion: number;
  account: CodexAccount;
}

/** `doctor --json`. */
export interface CodexDoctor {
  installed: boolean;
  path: string | null;
  version: string | null;
  codexHome: string | null;
  /** `file`, `keyring`, `auto` or `ephemeral`. */
  store: string | null;
  /** Why the sign-in store could not be read (a switch would fail too). */
  storeError: string | null;
  install: string;
}

/** `usage --json`: the shared report with Codex's token kinds, always an estimate. */
export type CodexUsage = Omit<UsageReport, "rows" | "total"> & {
  provider: "codex";
  estimate?: boolean;
  rows: CodexUsageRow[];
  total: CodexUsageRow;
};

/** A usage row plus Codex's token kinds: cached input and reasoning output. */
export type CodexUsageRow = UsageReport["rows"][number] & { cachedInput?: number; reasoning?: number };

const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

function parseWindow(value: unknown): CodexWindow | null {
  if (!value || typeof value !== "object") return null;
  const w = value as Record<string, unknown>;
  return {
    utilization: num(w.utilization),
    resetsAt: str(w.resetsAt),
    source: w.source === "api" || w.source === "log" ? w.source : null,
    readAt: str(w.readAt),
    expectedPct: num(w.expectedPct),
    projectedExhaustionAt: str(w.projectedExhaustionAt),
    willLastToReset: typeof w.willLastToReset === "boolean" ? w.willLastToReset : null,
  };
}

/** One account row; throws without a number. Lenient on everything else. */
export function parseCodexAccount(row: unknown): CodexAccount {
  const r = (row ?? {}) as Record<string, unknown>;
  if (typeof r.num !== "number") throw new Error("haryx printed a Codex account without a number");
  const u = r.usage as Record<string, unknown> | null | undefined;
  const usage = u && typeof u === "object" ? { fiveHour: parseWindow(u.fiveHour), sevenDay: parseWindow(u.sevenDay) } : null;
  return {
    num: r.num,
    alias: str(r.alias),
    active: r.active === true,
    provider: "codex",
    credential: r.credential === "api_key" ? "api_key" : "chatgpt",
    email: str(r.email),
    plan: str(r.plan),
    keyHint: str(r.keyHint),
    signedIn: r.signedIn !== false,
    usage,
  };
}

/** `list --json`'s stdout as parsed JSON; throws on anything but the contract's envelope. */
export function parseCodexList(value: unknown): CodexList {
  const v = (value ?? {}) as Record<string, unknown>;
  if (!Array.isArray(v.accounts)) throw new Error("haryx ai --provider codex list --json did not print an account list");
  return {
    schemaVersion: typeof v.schemaVersion === "number" ? v.schemaVersion : 1,
    provider: "codex",
    active: typeof v.active === "number" ? v.active : null,
    accounts: v.accounts.map(parseCodexAccount),
  };
}

/** `switch --json`; missing fields read as none. */
export function parseSwitched(value: unknown): CodexSwitched {
  const v = (value ?? {}) as Record<string, unknown>;
  const sessions = Array.isArray(v.helperSessions) ? v.helperSessions.filter((x): x is string => typeof x === "string") : [];
  return {
    active: num(v.active) ?? 0,
    warning: str(v.warning),
    savedNew: num(v.savedNew),
    helper: str(v.helper),
    helperSessions: sessions,
  };
}

/** The card's title: its alias, else the email, else "Account N". */
export function codexName(a: Pick<CodexAccount, "num" | "alias" | "email">): string {
  return a.alias ?? a.email ?? `Account ${a.num}`;
}

/** Stable across slot moves, as the backend's alert keys (`codex:<identity>`). */
export function codexIdentity(a: Pick<CodexAccount, "num" | "email" | "keyHint">): string {
  if (a.email) return a.email;
  if (a.keyHint) return `key-${a.keyHint}`;
  return `slot-${a.num}`;
}

const PLANS: Record<string, string> = {
  free: "Free",
  plus: "Plus",
  pro: "Pro",
  business: "Business",
  team: "Business",
  enterprise: "Enterprise",
  edu: "Edu",
};

/** "ChatGPT Plus", "ChatGPT", or "API key …abcd". */
export function codexKind(a: Pick<CodexAccount, "credential" | "plan" | "keyHint">): string {
  if (a.credential === "api_key") return a.keyHint ? `API key …${a.keyHint}` : "API key";
  if (!a.plan) return "ChatGPT";
  return `ChatGPT ${PLANS[a.plan] ?? a.plan.charAt(0).toUpperCase() + a.plan.slice(1)}`;
}

/** A Codex window in the shape the Tide Staff, pace and fill rules read. */
export function asUsageWindow(w: CodexWindow | null | undefined): UsageWindow | null {
  if (!w) return null;
  return {
    pct: w.utilization,
    resetsAt: w.resetsAt,
    expectedPct: w.expectedPct,
    projectedExhaustionAt: w.projectedExhaustionAt,
    willLastToReset: w.willLastToReset,
    aheadOfPace: w.expectedPct != null && w.utilization != null ? w.utilization > w.expectedPct : null,
  };
}

/** "in 2h 47m", "in 3d 4h", "now", or null without a reset time. */
export function resetsIn(iso: string | null | undefined, now: number): string | null {
  if (!iso) return null;
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return null;
  const minutes = Math.round((t - now) / 60_000);
  if (minutes <= 0) return "now";
  const days = Math.floor(minutes / 1440);
  const hours = Math.floor((minutes % 1440) / 60);
  if (days > 0) return `in ${days}d ${hours}h`;
  return hours > 0 ? `in ${hours}h ${minutes % 60}m` : `in ${minutes}m`;
}

/** "Read from Codex's logs" or "Read from the usage API", with how long ago. */
export function sourceLabel(w: CodexWindow | null | undefined, now: number): string | null {
  if (!w?.source) return null;
  const from = w.source === "log" ? "Codex's session logs" : "the usage API";
  const at = w.readAt ? Date.parse(w.readAt) : NaN;
  if (Number.isNaN(at)) return `From ${from}`;
  const minutes = Math.max(0, Math.round((now - at) / 60_000));
  const ago = minutes < 1 ? "just now" : minutes < 60 ? `${minutes} min ago` : `${Math.round(minutes / 60)} h ago`;
  return `From ${from}, ${ago}`;
}

/**
 * The forecast line: "Runs out Tue 14:00, before the reset" when the CLI says it won't last,
 * "Lasts to the reset" when it will, else null.
 */
export function forecastLine(w: CodexWindow | null | undefined, label: (iso: string) => string | null): { text: string; warn: boolean } | null {
  if (!w || w.willLastToReset == null) return null;
  if (w.willLastToReset) return { text: "Lasts to the reset", warn: false };
  const at = w.projectedExhaustionAt ? label(w.projectedExhaustionAt) : null;
  return { text: at ? `Runs out ${at}, before the reset` : "Runs out before the reset", warn: true };
}

/** Percent left of the tighter window, for the flyout's row; null without readings. */
export function codexLeft(a: CodexAccount): number | null {
  const used = [a.usage?.fiveHour?.utilization, a.usage?.sevenDay?.utilization].filter((p): p is number => p != null);
  if (used.length === 0) return null;
  return Math.max(0, Math.round(100 - Math.max(...used)));
}

/** A usage row's account key as the pane names it: "N. alias", "Unknown account", else "Account N". */
export function codexUsageLabel(key: string, accounts: readonly CodexAccount[]): string {
  if (key === "unknown") return "Unknown account";
  const a = accounts.find((x) => String(x.num) === key);
  if (!a) return `Account ${key}`;
  return a.alias || a.email ? `${a.num}. ${codexName(a)}` : `Account ${key}`;
}

/** `add-key -`: the key goes on stdin, never in argv. */
export function addKeyArgs(alias: string): string[] {
  const name = alias.trim();
  return [...CODEX, "add-key", "-", ...(name ? ["--alias", name] : []), "--json"];
}

/** `switch N --json`. */
export function switchArgs(num: number): string[] {
  return [...CODEX, "switch", String(num), "--json"];
}

/** `usage --by … --since … --json`. */
export function usageArgs(by: string, since: string): string[] {
  return [...CODEX, "usage", "--by", by, "--since", since, "--json"];
}

/** `doctor`'s verdict as a banner line, or null when Codex CLI is ready to switch. */
export function codexProblem(d: Pick<CodexDoctor, "installed" | "store" | "storeError"> | null): string | null {
  if (!d) return null;
  if (!d.installed) return "Codex CLI is not installed.";
  if (d.storeError) return `HaryX can't read Codex's sign-in store: ${d.storeError}`;
  if (d.store === "ephemeral") return "Codex keeps its sign-in in memory only (ephemeral), so HaryX can't switch it.";
  return null;
}

/** `doctor --json`, leniently. */
export function parseDoctor(value: unknown): CodexDoctor {
  const v = (value ?? {}) as Record<string, unknown>;
  return {
    installed: v.installed !== false,
    path: str(v.path),
    version: str(v.version),
    codexHome: str(v.codexHome),
    store: str(v.store),
    storeError: str(v.storeError),
    install: str(v.install) ?? "npm install -g @openai/codex",
  };
}

/**
 * A Codex session id or name as `codex resume` takes it (the backend checks the same): a letter or
 * digit first, never a `-` that would be read as an option, then letters, digits, `-` and `_`.
 */
export function isSessionId(id: string): boolean {
  const t = id.trim();
  return t.length <= 80 && /^[A-Za-z0-9][A-Za-z0-9_-]*$/.test(t);
}

/** One session in `sessions --json` (contract: packages/contracts/haryx/sessions-codex.json). */
export interface CodexSession {
  id: string;
  startedAt: string | null;
  updatedAt: string | null;
  cwd: string | null;
  project: string | null;
  /** Who ran it; null when HaryX can't tell. */
  account: { num: number; alias: string | null; email: string | null } | null;
  model: string | null;
  limits: { fiveHour: CodexWindow | null; sevenDay: CodexWindow | null } | null;
  /** Either window at 100%: offer "Continue on Another Account". */
  limitReached: boolean;
}

function parseSession(row: unknown): CodexSession[] {
  const r = (row ?? {}) as Record<string, unknown>;
  const id = str(r.id);
  if (!id) return [];
  const a = r.account as Record<string, unknown> | null | undefined;
  const l = r.limits as Record<string, unknown> | null | undefined;
  const account = a && typeof a === "object" && typeof a.num === "number" ? { num: a.num, alias: str(a.alias), email: str(a.email) } : null;
  const limits = l && typeof l === "object" ? { fiveHour: parseWindow(l.fiveHour), sevenDay: parseWindow(l.sevenDay) } : null;
  return [
    {
      id,
      startedAt: str(r.startedAt),
      updatedAt: str(r.updatedAt),
      cwd: str(r.cwd),
      project: str(r.project),
      account,
      model: str(r.model),
      limits,
      limitReached: r.limitReached === true,
    },
  ];
}

/** `sessions --json`'s list; rows without an id are dropped. */
export function parseCodexSessions(value: unknown): CodexSession[] {
  const v = (value ?? {}) as Record<string, unknown>;
  if (!Array.isArray(v.sessions)) throw new Error("haryx ai --provider codex sessions --json did not print a session list");
  return v.sessions.flatMap(parseSession);
}

/** `sessions --limit N --json`. */
export function sessionsArgs(limit: number): string[] {
  return [...CODEX, "sessions", "--limit", String(limit), "--json"];
}

/** The folder's last part, else the id's start. */
export function sessionTitle(s: Pick<CodexSession, "id" | "project">): string {
  return s.project ?? s.id.slice(0, 13);
}

export function sessionOwner(s: Pick<CodexSession, "account">): string {
  return s.account ? codexName(s.account) : "Unknown account";
}

/** The accounts a session can continue on: signed in, and not the one it ran on. */
export function handoffTargets(s: Pick<CodexSession, "account">, accounts: readonly CodexAccount[]): CodexAccount[] {
  return accounts.filter((a) => a.signedIn && a.num !== s.account?.num);
}

/** `repair --json`'s `repair`: the banner for a live sign-in HaryX doesn't know (macOS's words), else null. */
export function unknownSignIn(repair: unknown): string | null {
  const r = (repair ?? {}) as Record<string, unknown>;
  if (r.result !== "unknown") return null;
  return `Codex is signed in as ${str(r.email) ?? "an account"} HaryX doesn't know. Save it to switch back to it later.`;
}

/** "home · gpt-5.5-codex · 2 hr ago · /Users/me/code/app" (macOS's row detail). */
export function sessionDetail(s: CodexSession, now: number, ago: (at: number, now: number) => string): string {
  const parts = [sessionOwner(s)];
  if (s.model) parts.push(s.model);
  const at = s.updatedAt ? Date.parse(s.updatedAt) : NaN;
  if (Number.isFinite(at)) parts.push(ago(at, now));
  if (s.cwd) parts.push(s.cwd);
  return parts.join(" · ");
}

/** Codex auto-switch's threshold: the CLI takes 50–100; the control steps by 5. */
export const THRESHOLD_MIN = 50;
export const THRESHOLD_MAX = 100;
export const THRESHOLD_STEP = 5;

/** A threshold the CLI takes: a whole number from `THRESHOLD_MIN` to `THRESHOLD_MAX`. */
export function validThreshold(n: number): boolean {
  return Number.isInteger(n) && n >= THRESHOLD_MIN && n <= THRESHOLD_MAX;
}
