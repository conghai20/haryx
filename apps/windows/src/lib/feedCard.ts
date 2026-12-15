// What a feed account's card says in words (macOS FeedStatusLine, FeedBadges, the card's
// accessibility label). Pure, so the tests read it; ProviderCard draws it.

import { AT_LIMIT_PCT, hasUsage, providerName, type FeedAccount, type FeedWindow } from "./feed";

export const SIGN_IN_NEEDED = "Sign-in needed";
export const OUT_OF_ROTATION = "Off: out of rotation";
export const API_KEY_NOTE = "API key: billed per token, no 5-hour or weekly limit";
export const AT_LIMIT_HELP = "This window is used up. The account works again after its reset.";

/** What a Zed account says where others show their reading (macOS `SwapProviders.noUsageNote`). */
export function noUsageNote(provider: string): string {
  return `HaryX reads no usage for ${providerName(provider)}.`;
}

/** A window's label without Antigravity's model group ("Gemini Pro · 5-hour" → "5-hour"). */
export function shortLabel(w: Pick<FeedWindow, "label" | "group">): string {
  return w.group ? w.label.replace(`${w.group} · `, "") : w.label;
}

export interface StatusLine {
  text: string;
  warn: boolean;
}

/** The card's one status line: why there is no reading, or what to know about it; null for nothing. */
export function feedStatus(a: FeedAccount, lead: FeedWindow | null): StatusLine | null {
  if (!a.signedIn) return { text: SIGN_IN_NEEDED, warn: true };
  if (a.disabled) return { text: OUT_OF_ROTATION, warn: false };
  if (a.usageError) return { text: a.usageError, warn: true };
  if (a.windows.length === 0 && !hasUsage(a.provider)) return { text: noUsageNote(a.provider), warn: false };
  if (a.windows.length === 0) return { text: a.credential === "api_key" ? API_KEY_NOTE : "No reading yet", warn: false };
  const stale = a.windows.find((w) => w.stale);
  if (stale) return { text: `${stale.label}: last reading shown`, warn: false };
  if (lead?.group) return { text: `Closest to its limit: ${lead.group}`, warn: false };
  return null;
}

/** Whether the window is used up (the AT LIMIT badge). */
export function atLimit(w: FeedWindow | null | undefined): boolean {
  return (w?.pct ?? 0) >= AT_LIMIT_PCT;
}

/** A card's accessible name, summing up its reading: "home, Codex, 40% of 5-hour used, in use". */
export function readingLabel(name: string, provider: string, pct: number | null | undefined, span: string | null, inUse: boolean): string {
  const reading = pct == null ? "no reading" : `${Math.round(pct)}% of ${span ?? "its limit"} used`;
  return [name, provider, reading, inUse ? "in use" : null].filter((x) => x != null).join(", ");
}
