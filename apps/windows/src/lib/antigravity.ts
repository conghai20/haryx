// Antigravity CLI accounts (`haryx ai --provider antigravity …`): the JSON the CLI prints
// (contracts: packages/contracts/haryx/antigravity-list.json, antigravity-usage.json) and the words
// the panes show for it. Pure, so the tests read it without Tauri; the state lives in
// antigravity.svelte.ts.

import { geminiName } from "./gemini";
import { relativeTime } from "./text";

/** Every Antigravity command starts with these words. */
export const ANTIGRAVITY = ["ai", "--provider", "antigravity"] as const;

export interface AntigravityAccount {
  num: number;
  alias: string | null;
  /** The Google sign-in's email; null until the account has signed in. */
  email: string | null;
  signedIn: boolean;
  /** The account's own Antigravity profile folder. */
  profile: string;
}

/** `add`, `alias` and `remove` print this on success. */
export interface AntigravityResult {
  ok: true;
  account: AntigravityAccount;
  warnings: string[];
}

/** `ai --provider antigravity doctor --json`. */
export interface AntigravityDoctor {
  installed: boolean;
  path: string | null;
  version: string | null;
  supported: boolean;
  minVersion: string;
  install: string;
  accounts: number;
}

export interface Quota {
  /** The model group Google reports, e.g. "Gemini Models". */
  group: string;
  window: "weekly" | "5h" | string;
  /** 0..1 */
  remainingFraction: number;
  resetTime: string | null;
}

/** One account's quota (null when it could not be read) and why not. */
export interface AccountQuota {
  quota: Quota[] | null;
  error: string | null;
}

/** The row's title: its alias, else "Account N". */
export const antigravityName = geminiName;

/** The Antigravity sign-in window's title: "Sign In to Antigravity (work)". */
export function antigravitySignInTitle(a: Pick<AntigravityAccount, "num" | "alias">): string {
  return `Sign In to Antigravity (${antigravityName(a)})`;
}

/** `list --json`: the accounts, and whether a run without an account picks the one with most left. */
export interface AntigravityList {
  accounts: AntigravityAccount[];
  autoSwitch: boolean;
}

/** `usage --json`: quota by account number, and `next`, the account with the most quota left. */
export interface AntigravityUsage {
  quota: Map<number, AccountQuota>;
  next: number | null;
}

/** `list --json`'s stdout as parsed JSON; throws on anything but the contract's envelope. A CLI
 *  from before auto-switch prints no `autoSwitch`: off. */
export function parseAntigravityList(value: unknown): AntigravityList {
  const v = (value ?? {}) as Record<string, unknown>;
  if (!Array.isArray(v.accounts)) throw new Error("haryx ai --provider antigravity list --json did not print an account list");
  const accounts = v.accounts.map((row: unknown) => {
    const r = (row ?? {}) as Record<string, unknown>;
    if (typeof r.num !== "number") throw new Error("haryx printed an Antigravity account without a number");
    return {
      num: r.num,
      alias: typeof r.alias === "string" ? r.alias : null,
      email: typeof r.email === "string" ? r.email : null,
      signedIn: r.signedIn === true,
      profile: typeof r.profile === "string" ? r.profile : "",
    };
  });
  return { accounts, autoSwitch: v.autoSwitch === true };
}

/** `usage --json`'s stdout, keyed by account number; throws on anything but the contract's envelope. */
export function parseAntigravityUsage(value: unknown): AntigravityUsage {
  const v = (value ?? {}) as Record<string, unknown>;
  if (!Array.isArray(v.accounts)) throw new Error("haryx ai --provider antigravity usage --json did not print a quota list");
  const out = new Map<number, AccountQuota>();
  for (const row of v.accounts as Record<string, unknown>[]) {
    if (typeof row?.num !== "number") continue;
    out.set(row.num, {
      quota: Array.isArray(row.quota) ? (row.quota as Quota[]) : null,
      error: typeof row.error === "string" ? row.error : null,
    });
  }
  return { quota: out, next: typeof v.next === "number" ? v.next : null };
}

/** The window with the least left: the one that stops the account first. */
export function tightest(quota: Quota[] | null | undefined): Quota | null {
  return (quota ?? []).reduce<Quota | null>((min, q) => (!min || q.remainingFraction < min.remainingFraction ? q : min), null);
}

/** The account to lead with: `next` (most quota left), else the first signed in, else the first. */
export function leadAccount(accounts: AntigravityAccount[], next: number | null): AntigravityAccount | null {
  return accounts.find((a) => a.num === next) ?? accounts.find((a) => a.signedIn) ?? accounts[0] ?? null;
}

/** "Weekly", "5-hour", or the CLI's own word for a window HaryX does not know yet. */
export function windowLabel(window: string): string {
  if (window === "weekly") return "Weekly";
  if (window === "5h") return "5-hour";
  return window;
}

/** Whole percent left, 0..100. */
export function percentLeft(q: Quota): number {
  return Math.round(Math.min(1, Math.max(0, q.remainingFraction)) * 100);
}

const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/** "Mon 06:15" in this PC's time zone, or null for no (or an unreadable) reset time. */
export function resetLabel(iso: string | null): string | null {
  if (!iso) return null;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return null;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${DAYS[d.getDay()]} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** "91% left · resets Mon 06:15", or "100% left" without a reset time. */
export function quotaLabel(q: Quota): string {
  const reset = resetLabel(q.resetTime);
  return reset ? `${percentLeft(q)}% left · resets ${reset}` : `${percentLeft(q)}% left`;
}

/** `add --alias NAME --json`; no alias for an empty name. */
export function addArgs(alias: string): string[] {
  const name = alias.trim();
  return [...ANTIGRAVITY, "add", ...(name ? ["--alias", name] : []), "--json"];
}

/** Below this much left a figure turns amber; at none, red (Claude's warn and limit, read as left). */
export const LOW_QUOTA = 20;

export function quotaTier(q: Quota | null): "ok" | "warn" | "limit" {
  if (!q) return "ok";
  const left = percentLeft(q);
  return left <= 0 ? "limit" : left < LOW_QUOTA ? "warn" : "ok";
}

/** "resets in 4 days", or null for no (or an unreadable) reset time. */
export function resetsIn(iso: string | null, now: number): string | null {
  const at = iso ? new Date(iso).getTime() : NaN;
  return Number.isNaN(at) ? null : `resets ${relativeTime(at, now)}`;
}
