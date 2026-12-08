// The words a reading carries besides its colour, so near-limit, ahead-of-pace and at-limit read
// without colour too, and when an account at its limit works again. macOS `LimitState.swift`.

import { exhausted } from "./handoff";
import type { FeedAccount } from "./feed";
import type { Account } from "./types";

export const AT_PCT = 100;
export const NEAR_PCT = 85;

/** "at limit", "near limit", "ahead of pace", or null on pace (the word beside a reading). */
export function readingCue(pct: number | null | undefined, aheadOfPace: boolean): string | null {
  if (pct == null) return null;
  if (pct >= AT_PCT) return "at limit";
  if (pct >= NEAR_PCT) return "near limit";
  return aheadOfPace ? "ahead of pace" : null;
}

const sameDay = (a: Date, b: Date) =>
  a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();

/** "At limit until 21:00" (today), "At limit until Wed 21:00" (another day), or "At limit". */
export function atLimitUntil(iso: string | null | undefined, now: number = Date.now()): string {
  const reset = iso ? new Date(iso) : null;
  if (!reset || Number.isNaN(reset.getTime()) || reset.getTime() <= now) return "At limit";
  const time = reset.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (sameDay(reset, new Date(now))) return `At limit until ${time}`;
  return `At limit until ${reset.toLocaleDateString([], { weekday: "short" })} ${time}`;
}

const latest = (isos: (string | null | undefined)[]): string | null =>
  isos.filter((x): x is string => !!x).sort((a, b) => Date.parse(b) - Date.parse(a))[0] ?? null;

/** When the latest Claude window at its limit resets. */
export function limitResetsAt(a: Account): string | null {
  return latest([a.usage?.fiveHour, a.usage?.sevenDay].filter((w) => (w?.pct ?? 0) >= AT_PCT).map((w) => w?.resetsAt));
}

/** A Claude account's "At limit until …", or null while it has headroom. */
export function claudeLimitNote(a: Account, now: number = Date.now()): string | null {
  return exhausted(a) ? atLimitUntil(limitResetsAt(a), now) : null;
}

/** Another provider's account is at 100% of some window. */
export function feedAtLimit(a: FeedAccount): boolean {
  return a.windows.some((w) => (w.pct ?? 0) >= AT_PCT);
}

/** Another provider's "At limit until …", or null while it has headroom. */
export function feedLimitNote(a: FeedAccount, now: number = Date.now()): string | null {
  if (!feedAtLimit(a)) return null;
  return atLimitUntil(latest(a.windows.filter((w) => (w.pct ?? 0) >= AT_PCT).map((w) => w.resetsAt)), now);
}

/** The 5-hour run-out row: "Ran out at 21:01" once the time has passed (macOS LimitCopy.runOut). */
export function runOutRow(iso: string, clock: string, now: number = Date.now()): { label: string; value: string; past: boolean } {
  return new Date(iso).getTime() <= now
    ? { label: "5-hour", value: `Ran out at ${clock}`, past: true }
    : { label: "5-hour run-out", value: clock, past: false };
}

/** A usage reading is stale once it is older than three refresh intervals. */
export function isStale(ageSeconds: number | null | undefined, refreshSeconds: number | null | undefined): boolean {
  if (ageSeconds == null || !Number.isFinite(ageSeconds)) return false;
  return ageSeconds > 3 * Math.max(refreshSeconds ?? 60, 1);
}
