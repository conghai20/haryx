// The account overview the web opens on: every account of every tool on every machine. Claude accounts
// carry their newest quota reading, the machine that took it, and seven days of weekly readings. Synced readings are history,
// never live: the web says when and where each one was read and claims nothing about "now".
import type { RosterAccount, SyncedAccount, Synced } from "./synced";
import { normEmail } from "./usagestats";
import { relativeTime } from "@win/lib/text";
import { providerName, providerOrder } from "@win/lib/feed";
import { resolve as resolveMascots, seededStyle, type Style as MascotStyle } from "@win/lib/mascot";

export interface AccountReading {
  /** Unix seconds. */
  at: number;
  machineId: string;
  fiveHourPct: number | null;
  sevenDayPct: number | null;
}

export interface WeekPoint {
  at: number;
  pct: number;
}

export interface AccountOverview {
  /** Claude: `email|organizationUuid`; the other tools: the account's row. Unique. */
  id: string;
  provider: string;
  /** "Claude", "Codex", … */
  providerName: string;
  /** Claude's synced settings; null for the other tools. */
  account: SyncedAccount | null;
  /** Alias, else email or key. */
  title: string;
  /** What the title leaves out: the email or key behind an alias, else the organization or plan. */
  detail: string;
  /** The newest reading of this account's email on any machine, or null. */
  reading: AccountReading | null;
  /** 7-day readings taken in the seven days before `now`, oldest first. */
  week: WeekPoint[];
  /** Machines that have this account or synced usage for it, sorted. */
  machineIds: string[];
  /** Those of them where its sign-in no longer works. */
  signedOutIds: string[];
  /** The account's mascot, as the apps chose it (`app-prefs`), else one assigned the same way. */
  mascot: MascotStyle;
}

export interface Overview {
  accounts: AccountOverview[];
  /** The account read most recently, when any account has a reading. */
  lastUsed: AccountOverview | null;
}

export const WEEK_S = 7 * 86_400;

/** Which fill a reading gets: the normal one, amber from 85%, red at 100% (Three-Step Fill Rule). */
export type Fill = "normal" | "amber" | "red";
export function fillOf(pct: number | null): Fill {
  if (pct === null) return "normal";
  if (pct >= 100) return "red";
  if (pct >= 85) return "amber";
  return "normal";
}

/** A percentage clamped to the 0-100 a staff can draw. */
export const clampPct = (pct: number | null) => (pct === null ? 0 : Math.min(100, Math.max(0, pct)));

export const accountId = (a: SyncedAccount) => `${a.email}|${a.organizationUuid}`;

/** The other tools' accounts, one per account however many machines have it. */
function toolAccounts(synced: Synced): AccountOverview[] {
  const byId = new Map<string, { account: RosterAccount; on: string[]; out: string[] }>();
  // Newest list first, so its alias and plan are the ones shown.
  for (const { machineId, accounts } of synced.rosters) {
    for (const account of accounts) {
      if (account.provider === "claude") continue;
      const seen = byId.get(account.id) ?? { account, on: [], out: [] };
      byId.set(account.id, { ...seen, on: [...seen.on, machineId], out: account.signedIn ? seen.out : [...seen.out, machineId] });
    }
  }
  for (const account of synced.named) if (!byId.has(account.id)) byId.set(account.id, { account, on: [], out: [] });

  return [...byId.values()]
    .map(({ account: a, on, out }): AccountOverview => {
      // The apps' own key (`seedOf`), so a mascot chosen there shows here.
      const mascotKey = `${a.provider}|${a.email ?? a.id}`;
      return {
        id: a.id,
        provider: a.provider,
        providerName: providerName(a.provider),
        account: null,
        title: a.alias ?? a.name,
        detail: a.alias ? a.name : (a.plan ?? ""),
        reading: null,
        week: [],
        machineIds: [...new Set(on)].sort(),
        signedOutIds: [...new Set(out)].sort(),
        mascot: resolveMascots(synced.mascotStyles, [mascotKey])[mascotKey] ?? seededStyle(mascotKey),
      };
    })
    .sort((a, b) => providerOrder(a.provider) - providerOrder(b.provider) || a.title.localeCompare(b.title));
}

/** Which machines list a Claude account: by email, and by organization when both name one. */
function claudeMachines(synced: Synced, account: SyncedAccount): string[] {
  const email = normEmail(account.email);
  const same = (r: RosterAccount) =>
    r.provider === "claude" && normEmail(r.email) === email && (!r.organizationUuid || !account.organizationUuid || r.organizationUuid === account.organizationUuid);
  return synced.rosters.filter((r) => r.accounts.some(same)).map((r) => r.machineId);
}

export function overview(synced: Synced, now: number): Overview {
  const latest = new Map<string, AccountReading>();
  const week = new Map<string, WeekPoint[]>();
  const machines = new Map<string, Set<string>>();
  const since = now - WEEK_S;

  for (const body of synced.usage) {
    for (const row of body.days) {
      const email = normEmail(row.account);
      if (!email) continue;
      const set = machines.get(email) ?? new Set<string>();
      set.add(body.machineId);
      machines.set(email, set);
    }
    for (const q of body.quota) {
      const email = normEmail(q.account);
      if (!email) continue;
      const prev = latest.get(email);
      if (!prev || q.at > prev.at) {
        latest.set(email, { at: q.at, machineId: body.machineId, fiveHourPct: q.fiveHourPct, sevenDayPct: q.sevenDayPct });
      }
      if (q.sevenDayPct !== null && q.at >= since && q.at <= now) {
        const points = week.get(email) ?? [];
        points.push({ at: q.at, pct: q.sevenDayPct });
        week.set(email, points);
      }
    }
  }

  const mascots = resolveMascots(synced.mascotStyles, synced.accounts.map(accountId));
  const claude = synced.accounts.map((account): AccountOverview => {
    const email = normEmail(account.email) ?? "";
    return {
      id: accountId(account),
      provider: "claude",
      providerName: providerName("claude"),
      account,
      title: account.alias ?? account.email,
      detail: account.alias ? account.email : account.organizationName,
      reading: latest.get(email) ?? null,
      week: (week.get(email) ?? []).sort((a, b) => a.at - b.at),
      machineIds: [...new Set([...(machines.get(email) ?? []), ...claudeMachines(synced, account)])].sort(),
      signedOutIds: [],
      mascot: mascots[accountId(account)]!,
    };
  });

  const accounts = [...claude, ...toolAccounts(synced)];
  let lastUsed: AccountOverview | null = null;
  for (const a of accounts) {
    if (a.reading && (!lastUsed || a.reading.at > lastUsed.reading!.at)) lastUsed = a;
  }
  return { accounts, lastUsed };
}

/** "2 min ago", "3 hr ago", "2 days ago": the same wording as Machines (`lastSeen`). */
export const ago = (at: number, now: number): string => relativeTime(at * 1000, now * 1000);

/** A reading older than this no longer says much about the account today, so it is drawn as stale. */
export const STALE_AFTER_S = 24 * 3600;
export const isStale = (at: number, now: number): boolean => now - at > STALE_AFTER_S;

/** An email split for display: the part before "@" leads, "@domain" follows. Null for a non-email. */
export function splitEmail(title: string): { local: string; domain: string } | null {
  const at = title.lastIndexOf("@");
  return at > 0 && !title.includes(" ") ? { local: title.slice(0, at), domain: title.slice(at) } : null;
}

/** Text cut before ".", "-", "_" and "@", so a long address breaks (and truncates) between words, never after a dot. */
export const breakable = (text: string): string[] => text.split(/(?=[.\-_@])/);

/**
 * The Week Tide's path over the seven days before `now`, in a `width` x `height` box: the area
 * under the readings and its top line. Null with fewer than two points.
 */
export function weekPath(points: readonly WeekPoint[], now: number, width: number, height: number): { area: string; line: string } | null {
  if (points.length < 2) return null;
  const x = (at: number) => ((at - (now - WEEK_S)) / WEEK_S) * width;
  const y = (pct: number) => height - (clampPct(pct) / 100) * height;
  const coords = points.map((p) => `${x(p.at).toFixed(1)} ${y(p.pct).toFixed(1)}`);
  const line = `M${coords.join(" L")}`;
  const first = x(points[0]!.at).toFixed(1);
  const last = x(points[points.length - 1]!.at).toFixed(1);
  return { line, area: `${line} L${last} ${height} L${first} ${height} Z` };
}

/** The most accounts the Overview lists as needing attention; the rest live on Accounts. */
export const ATTENTION_MAX = 4;

/**
 * Accounts worth a look now: any reading at 85% or more, or a reading gone stale, fullest first.
 * The account used last is left out: the Overview shows it above.
 */
export function needsAttention(view: Overview, now: number): AccountOverview[] {
  const peak = (a: AccountOverview) => Math.max(a.reading?.fiveHourPct ?? 0, a.reading?.sevenDayPct ?? 0);
  return view.accounts
    .filter((a) => a.id !== view.lastUsed?.id && a.reading)
    .filter((a) => peak(a) >= 85 || isStale(a.reading!.at, now))
    .sort((a, b) => peak(b) - peak(a))
    .slice(0, ATTENTION_MAX);
}
