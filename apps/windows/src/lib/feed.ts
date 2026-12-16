// Every provider's accounts in one shape: `haryx ai accounts --json` (contract:
// packages/contracts/haryx/accounts-all.json), the provider table the AI pages share, and the
// app-side state around them (the flyout's open row, the provider filter). Pure, so the tests read
// it without Tauri; the polling lives in feed.svelte.ts.

import { parseAntigravityList, type AccountQuota, type AntigravityAccount, type AntigravityList } from "./antigravity";
import { parseCodexList, type CodexList, type CodexWindow } from "./codex";
import { parseGeminiList, type GeminiList } from "./gemini";
import { FIVE_HOUR_S, SEVEN_DAY_S } from "./tide";
import type { UsageWindow } from "./types";

export interface FeedWindow {
  /** `fiveHour`, `sevenDay` or `other`. */
  kind: string;
  label: string;
  /** Percent used, 0..100; null when unknown. */
  pct: number | null;
  resetsAt: string | null;
  expectedPct: number | null;
  projectedExhaustionAt: string | null;
  willLastToReset: boolean | null;
  readAt: string | null;
  stale: boolean;
  /** Antigravity's model group. */
  group: string | null;
}

export interface FeedSupports {
  switch: boolean;
  sessions: boolean;
  autoSwitch: boolean;
  wake: boolean;
  mappings: boolean;
  profiles: boolean;
}

export interface FeedProvider {
  id: string;
  name: string;
  active: number | null;
  autoSwitch: { on: boolean; threshold: number | null } | null;
  supports: FeedSupports;
  /** Why this provider could not be read; its accounts are then absent. */
  error: string | null;
  /** Its list envelope without the accounts. */
  extras: Record<string, unknown> | null;
}

export interface FeedAccount {
  /** `provider:num`. */
  id: string;
  provider: string;
  num: number;
  alias: string | null;
  email: string | null;
  /** Alias, email, `Key …hint` or `Account N`. */
  label: string;
  plan: string | null;
  credential: string | null;
  keyHint: string | null;
  active: boolean;
  signedIn: boolean;
  disabled: boolean;
  usageError: string | null;
  windows: FeedWindow[];
  /** The provider's own account object, for its store to parse. */
  extras: unknown;
}

export interface Feed {
  providers: FeedProvider[];
  accounts: FeedAccount[];
}

const str = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const bool = (v: unknown): boolean | null => (typeof v === "boolean" ? v : null);
const obj = (v: unknown): Record<string, unknown> => (v && typeof v === "object" ? (v as Record<string, unknown>) : {});

function parseWindow(value: unknown): FeedWindow {
  const w = obj(value);
  return {
    kind: str(w.kind) ?? "other",
    label: str(w.label) ?? "",
    pct: num(w.pct),
    resetsAt: str(w.resetsAt),
    expectedPct: num(w.expectedPct),
    projectedExhaustionAt: str(w.projectedExhaustionAt),
    willLastToReset: bool(w.willLastToReset),
    readAt: str(w.readAt),
    stale: w.stale === true,
    group: str(w.group),
  };
}

function parseProvider(value: unknown): FeedProvider {
  const p = obj(value);
  const id = str(p.id);
  if (!id) throw new Error("haryx printed a provider without an id");
  const s = obj(p.supports);
  const auto = p.autoSwitch && typeof p.autoSwitch === "object" ? obj(p.autoSwitch) : null;
  return {
    id,
    name: str(p.name) ?? id,
    active: num(p.active),
    autoSwitch: auto ? { on: auto.on === true, threshold: num(auto.threshold) } : null,
    supports: {
      switch: s.switch === true,
      sessions: s.sessions === true,
      autoSwitch: s.autoSwitch === true,
      wake: s.wake === true,
      mappings: s.mappings === true,
      profiles: s.profiles === true,
    },
    error: str(obj(p.error).message),
    extras: p.extras && typeof p.extras === "object" ? obj(p.extras) : null,
  };
}

function parseAccount(value: unknown): FeedAccount {
  const a = obj(value);
  const provider = str(a.provider);
  const n = num(a.num);
  if (!provider || n == null) throw new Error("haryx printed an account without a provider or number");
  return {
    id: str(a.id) ?? `${provider}:${n}`,
    provider,
    num: n,
    alias: str(a.alias),
    email: str(a.email),
    label: str(a.label) ?? `Account ${n}`,
    plan: str(a.plan),
    credential: str(a.credential),
    keyHint: str(a.keyHint),
    active: a.active === true,
    signedIn: a.signedIn !== false,
    disabled: a.disabled === true,
    usageError: str(a.usageError),
    windows: Array.isArray(a.windows) ? a.windows.map(parseWindow) : [],
    extras: a.extras ?? null,
  };
}

/** `ai accounts --json`'s stdout as parsed JSON; throws on anything but the contract's envelope. */
export function parseFeed(value: unknown): Feed {
  const v = obj(value);
  if (!Array.isArray(v.providers) || !Array.isArray(v.accounts)) {
    throw new Error("haryx ai accounts --json did not print a provider list");
  }
  return { providers: v.providers.map(parseProvider), accounts: v.accounts.map(parseAccount) };
}

/**
 * `fresh` (a read of `ids`, every provider when null) laid over `old`: the other providers keep their
 * last reading, and a provider whose fresh read failed keeps its last accounts under its error (as
 * macOS `FeedStore.apply`), so a passing failure leaves its cards with the error caption.
 */
export function mergeFeed(old: Feed | null, fresh: Feed, ids: readonly string[] | null): Feed {
  if (!old) return fresh;
  const failed = new Set(fresh.providers.filter((p) => p.error).map((p) => p.id));
  const read = (id: string) => (ids ? ids.includes(id) : fresh.providers.some((p) => p.id === id));
  const providers = [...old.providers.filter((p) => !read(p.id)), ...fresh.providers];
  return {
    providers: providers.sort((a, b) => providerOrder(a.id) - providerOrder(b.id)),
    accounts: [
      ...old.accounts.filter((a) => !read(a.provider) || failed.has(a.provider)),
      ...fresh.accounts.filter((a) => !failed.has(a.provider)),
    ],
  };
}

/**
 * The whole read of `ids` failed (not one provider): each gets `message` as its error, keeping its
 * last name, settings and accounts (macOS `FeedStore.refresh`). Providers not read are untouched.
 */
export function failFeed(old: Feed | null, ids: readonly string[], message: string): Feed {
  const last = (id: string) => old?.providers.find((p) => p.id === id);
  const failed: FeedProvider[] = ids.map((id) => {
    const p = last(id);
    return { id, name: p?.name ?? providerName(id), active: p?.active ?? null, autoSwitch: p?.autoSwitch ?? null, supports: p?.supports ?? NO_SUPPORT, error: message, extras: p?.extras ?? null };
  });
  return mergeFeed(old, { providers: failed, accounts: [] }, ids);
}

/** The window with the least left (the highest use): the one that stops the account first. */
export function tightestWindow(windows: readonly FeedWindow[]): FeedWindow | null {
  return windows.reduce<FeedWindow | null>((max, w) => (w.pct != null && (max?.pct == null || w.pct > max.pct) ? w : max), null);
}

/** Seconds in a window of `kind`, for the pace tick; null for one without a known length. */
export function windowSeconds(kind: string): number | null {
  return kind === "fiveHour" ? FIVE_HOUR_S : kind === "sevenDay" ? SEVEN_DAY_S : null;
}

/** A feed window in the shape the Tide Staff, pace and fill rules read. A window of unknown length
 *  has no linear pace, so its reset stays out of it. */
export function tideWindow(w: FeedWindow | null | undefined): UsageWindow | null {
  if (!w) return null;
  return {
    pct: w.pct,
    resetsAt: windowSeconds(w.kind) ? w.resetsAt : null,
    expectedPct: w.expectedPct,
    projectedExhaustionAt: w.projectedExhaustionAt,
    willLastToReset: w.willLastToReset,
  };
}

/** The other window shown under the tightest: the week under a 5-hour lead, else the 5-hour. */
export function secondWindow(windows: readonly FeedWindow[], lead: FeedWindow | null): FeedWindow | null {
  const rest = windows.filter((w) => w !== lead);
  return rest.find((w) => w.kind === (lead?.kind === "sevenDay" ? "fiveHour" : "sevenDay")) ?? rest[0] ?? null;
}

// ---- The provider table ----

/** Every provider the app knows, in display order. A provider the feed adds later is shown after
 *  them with its feed name and a plain logo. */
export const PROVIDERS = [
  { id: "claude", name: "Claude" },
  { id: "gemini", name: "Gemini" },
  { id: "antigravity", name: "Antigravity" },
  { id: "codex", name: "Codex" },
  { id: "grok", name: "Grok" },
  { id: "copilot", name: "GitHub Copilot" },
  { id: "zed", name: "Zed" },
  { id: "kiro", name: "Kiro" },
] as const;

export type KnownProvider = (typeof PROVIDERS)[number]["id"];

/** The providers this app polls through the feed (Claude keeps its own store). */
export const FEED_PROVIDERS: readonly string[] = PROVIDERS.filter((p) => p.id !== "claude").map((p) => p.id);

export function providerOrder(id: string): number {
  const i = PROVIDERS.findIndex((p) => p.id === id);
  return i < 0 ? PROVIDERS.length : i;
}

export function isKnown(id: string): id is KnownProvider {
  return PROVIDERS.some((p) => p.id === id);
}

/** The logo `Icon` draws for `id`: its own, or the plain one for a provider the app does not know. */
/** Providers with usage readings: Zed has none, so it shows no figure and no bar (and no "No reading yet"). */
export function hasUsage(id: string): boolean {
  return id !== "zed";
}

export function logoOf(id: string): KnownProvider | "provider" {
  return isKnown(id) ? id : "provider";
}

export function providerName(id: string, feed?: Feed | null): string {
  return PROVIDERS.find((p) => p.id === id)?.name ?? feed?.providers.find((p) => p.id === id)?.name ?? id;
}

/** Below this a provider badge's logo stops reading, so even an 18px mascot's badge is this wide. */
export const BADGE_MIN = 10;

/** The provider badge's diameter on a mascot of `size` (DESIGN.md Provider Badge), floored at `BADGE_MIN`. */
export function badgeDiameter(size: number): number {
  return Math.max(BADGE_MIN, Math.round(size * 0.42));
}

/** `ai accounts --only <ids> --json`; every feed provider when `ids` is null. */
export function feedArgs(ids: readonly string[] | null): string[] {
  return ["ai", "accounts", ...(ids && ids.length ? ["--only", ids.join(",")] : []), "--json"];
}

/** A haryx older than the feed: clap's words for a subcommand it does not have. */
export function isUnknownCommand(message: string): boolean {
  // "invalid value" only for `--only`: an older haryx that lacks a provider rejects its id there
  // (clap's "invalid value 'grok' for '--only <ONLY>'"); any other invalid value is a real error.
  return /unrecognized subcommand|unexpected argument|invalid subcommand|unknown command|invalid value '[^']*' for '--only\b/i.test(message);
}

// ---- Handing each store its accounts ----

function accountsOf(feed: Feed, provider: string): unknown[] {
  return feed.accounts.filter((a) => a.provider === provider).map((a) => a.extras);
}

const providerOf = (feed: Feed, id: string) => feed.providers.find((p) => p.id === id) ?? null;

/** Codex's list as `list --json` prints it; null when the feed did not read Codex. */
export function codexListFrom(feed: Feed): CodexList | null {
  const p = providerOf(feed, "codex");
  return p && !p.error ? parseCodexList({ active: p.active, accounts: accountsOf(feed, "codex") }) : null;
}

export function geminiListFrom(feed: Feed): GeminiList | null {
  const p = providerOf(feed, "gemini");
  return p && !p.error ? parseGeminiList({ active: p.active, accounts: accountsOf(feed, "gemini") }) : null;
}

export function antigravityListFrom(feed: Feed): AntigravityList | null {
  const p = providerOf(feed, "antigravity");
  if (!p || p.error) return null;
  return parseAntigravityList({ accounts: accountsOf(feed, "antigravity"), autoSwitch: p.autoSwitch?.on ?? p.extras?.autoSwitch });
}

/** Antigravity's quota by account, as `usage --json` gives it, rebuilt from the feed's windows. */
export function antigravityQuota(feed: Feed): Map<number, AccountQuota> {
  const out = new Map<number, AccountQuota>();
  for (const a of feed.accounts.filter((x) => x.provider === "antigravity")) {
    const quota = a.windows
      .filter((w) => w.pct != null)
      .map((w) => ({
        group: w.group ?? "Models",
        window: w.kind === "fiveHour" ? "5h" : w.kind === "sevenDay" ? "weekly" : w.label,
        remainingFraction: Math.max(0, Math.min(1, 1 - (w.pct ?? 0) / 100)),
        resetTime: w.resetsAt,
      }));
    out.set(a.num, { quota: quota.length ? quota : null, error: a.usageError });
  }
  return out;
}

/** The signed-in account with the most left by its tightest window, the first of a tie: the one
 *  `haryx ai run` starts as with no account named (macOS `Feed.mostLeft`). Null with no reading. */
export function mostLeft(accounts: readonly FeedAccount[]): FeedAccount | null {
  let best: { a: FeedAccount; used: number } | null = null;
  for (const a of accounts) {
    const used = a.signedIn ? tightestWindow(a.windows)?.pct : null;
    if (used != null && (!best || used < best.used)) best = { a, used };
  }
  return best?.a ?? null;
}

/** The account a provider stands for (macOS `FeedStore.inUse`): the active one, else the one with
 *  the most left (Antigravity has none active), else the first signed in, else the first. */
export function inUseOf(accounts: readonly FeedAccount[]): FeedAccount | null {
  return accounts.find((a) => a.active) ?? mostLeft(accounts) ?? accounts.find((a) => a.signedIn) ?? accounts[0] ?? null;
}

/** The Antigravity account with the most quota left (what a run without an account starts as). */
export function antigravityNext(feed: Feed): number | null {
  return mostLeft(feed.accounts.filter((x) => x.provider === "antigravity"))?.num ?? null;
}

// ---- An older haryx ----

const NO_SUPPORT: FeedSupports = { switch: false, sessions: false, autoSwitch: false, wake: false, mappings: false, profiles: false };

function legacyProvider(id: string, active: number | null, supports: Partial<FeedSupports>, autoSwitch: FeedProvider["autoSwitch"] = null): FeedProvider {
  return { id, name: providerName(id), active, autoSwitch, supports: { ...NO_SUPPORT, ...supports }, error: null, extras: null };
}

function legacyAccount(provider: string, a: { num: number; alias: string | null; email?: string | null }, rest: Partial<FeedAccount>): FeedAccount {
  return {
    id: `${provider}:${a.num}`,
    provider,
    num: a.num,
    alias: a.alias,
    email: a.email ?? null,
    label: a.alias ?? a.email ?? (rest.keyHint ? `Key …${rest.keyHint}` : `Account ${a.num}`),
    plan: null,
    credential: null,
    keyHint: null,
    active: false,
    signedIn: true,
    disabled: false,
    usageError: null,
    windows: [],
    extras: a,
    ...rest,
  };
}

function codexWindow(kind: string, label: string, w: CodexWindow | null): FeedWindow[] {
  if (!w || w.utilization == null) return [];
  const { utilization, source: _source, ...rest } = w;
  return [{ kind, label, pct: utilization, stale: false, group: null, ...rest }];
}

/**
 * What the old per-provider commands gave, in the feed's shape, so the AI pages draw it the same. A
 * provider whose own list failed (`errors`) is an entry with that error and no accounts, so its
 * header says why (and `mergeFeed` keeps its last accounts).
 */
export function legacyFeed(
  parts: {
    codex: CodexList | null;
    gemini: GeminiList | null;
    antigravity: { accounts: AntigravityAccount[] | null; autoSwitch: boolean; usage: Map<number, AccountQuota> | null };
  },
  errors: Readonly<Record<string, string | null | undefined>> = {},
): Feed {
  const providers: FeedProvider[] = [];
  const accounts: FeedAccount[] = [];
  const failed = (id: string) => (errors[id] ? { ...legacyProvider(id, null, {}), error: errors[id] } : null);
  for (const id of ["gemini", "antigravity", "codex"]) {
    const p = failed(id);
    if (p) providers.push(p);
  }
  parts = {
    codex: errors.codex ? null : parts.codex,
    gemini: errors.gemini ? null : parts.gemini,
    antigravity: errors.antigravity ? { ...parts.antigravity, accounts: null } : parts.antigravity,
  };
  if (parts.gemini) {
    providers.push(legacyProvider("gemini", parts.gemini.active, { switch: true }));
    for (const a of parts.gemini.accounts) {
      accounts.push(legacyAccount("gemini", a, { active: a.active, credential: a.credential, keyHint: a.keyHint }));
    }
  }
  if (parts.antigravity.accounts) {
    const on = parts.antigravity.autoSwitch;
    providers.push(legacyProvider("antigravity", null, { autoSwitch: true }, { on, threshold: null }));
    for (const a of parts.antigravity.accounts) {
      const q = parts.antigravity.usage?.get(a.num);
      const windows = (q?.quota ?? []).map((x) => {
        const kind = x.window === "5h" ? "fiveHour" : x.window === "weekly" ? "sevenDay" : "other";
        const span = kind === "fiveHour" ? "5-hour" : kind === "sevenDay" ? "Week" : x.window;
        const pct = Math.round((1 - x.remainingFraction) * 1000) / 10;
        return { kind, label: `${x.group} · ${span}`, pct, resetsAt: x.resetTime, expectedPct: null, projectedExhaustionAt: null, willLastToReset: null, readAt: null, stale: false, group: x.group };
      });
      accounts.push(legacyAccount("antigravity", a, { credential: "google", signedIn: a.signedIn, windows, usageError: q?.error ?? null }));
    }
  }
  if (parts.codex) {
    providers.push(legacyProvider("codex", parts.codex.active, { switch: true, sessions: true, autoSwitch: true }));
    for (const a of parts.codex.accounts) {
      const windows = [...codexWindow("fiveHour", "5-hour", a.usage?.fiveHour ?? null), ...codexWindow("sevenDay", "Week", a.usage?.sevenDay ?? null)];
      accounts.push(legacyAccount("codex", a, { active: a.active, plan: a.plan, credential: a.credential, keyHint: a.keyHint, signedIn: a.signedIn, windows }));
    }
  }
  return { providers, accounts };
}

// ---- What is shown ----

/**
 * Providers the AI pages, the filter and the flyout show, in provider order (macOS
 * `ProviderRules.shown`): Claude unless it is hidden (its own empty state takes a first run), any
 * other with accounts or a failed read, so an error is never invisible. Claude when nothing else is
 * left, so the flyout always has a row.
 */
export function shownProviders(feed: Feed | null, hidden: readonly string[]): string[] {
  const ids = new Set<string>(["claude"]);
  for (const p of feed?.providers ?? []) {
    if (p.id !== "claude" && (p.error || feed?.accounts.some((a) => a.provider === p.id))) ids.add(p.id);
  }
  const shown = [...ids].filter((id) => !hidden.includes(id)).sort((a, b) => providerOrder(a) - providerOrder(b));
  return shown.length ? shown : ["claude"];
}

/** At or over this the tightest window is "at limit"; from `NEAR_LIMIT_PCT` below it, "near limit". */
export const AT_LIMIT_PCT = 100;
export const NEAR_LIMIT_PCT = 90;

/**
 * A folded section header's summary, from each account's tightest window (% used): "2 at limit ·
 * 1 near limit"; null when both counts are zero.
 */
export function foldedSummary(pcts: readonly (number | null | undefined)[]): string | null {
  const at = pcts.filter((p) => p != null && p >= AT_LIMIT_PCT).length;
  const near = pcts.filter((p) => p != null && p >= NEAR_LIMIT_PCT && p < AT_LIMIT_PCT).length;
  const parts = [at ? `${at} at limit` : null, near ? `${near} near limit` : null].filter((x) => x != null);
  return parts.length ? parts.join(" · ") : null;
}

/** The saved flyout row (once the provider tab): shared by the dashboard and the flyout. */
export const OPEN_ROW_KEY = "haryx.aiProvider";
/** The Accounts / Usage / Sessions filter: "all" or a provider id, on this PC. */
export const FILTER_KEY = "haryx.providerFilter";
/** Provider sections collapsed on Accounts and Usage (a JSON array of ids). This PC only. */
export const COLLAPSED_PROVIDERS_KEY = "haryx.collapsedProviders";

/** The collapsed ids as stored; anything unreadable reads as none collapsed. */
export function parseCollapsed(raw: string | null): string[] {
  try {
    const v: unknown = JSON.parse(raw ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/**
 * The open row from what an earlier version saved: the tabbed version's `google` becomes
 * Antigravity when it has an account, else Gemini; nothing saved is Claude. Idempotent.
 */
export function migrateOpenRow(saved: string | null, antigravityHasAccounts: boolean): string {
  if (!saved) return "claude";
  if (saved === "google") return antigravityHasAccounts ? "antigravity" : "gemini";
  return saved;
}

export function readKey(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writeKey(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // A per-PC convenience: without storage it starts from the default next time.
  }
}
