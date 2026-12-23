// Sample data for the dev preview (preview.html): ten accounts on three machines with a week of
// readings, so every screen can be looked at without signing in. Never imported by the app.
import type { Roster, Synced, SyncedAccount } from "../lib/synced";
import type { Consent, HaryxMachine, UsageSync, UsageSyncDay } from "../lib/types";
import type { TeamDetail, TeamList } from "../lib/teams";
import type { ServerProfile } from "../lib/profiles";

const HOUR = 3600;
const MACHINES = [
  { id: "a1f0c9d2e4b54a1c9f3e", name: "MacBook Pro", os: "macos", lagH: 0.2 },
  { id: "b7e2d4c1a9f04e6b8d21", name: "Studio Mac mini", os: "macos", lagH: 2 },
  { id: "c3d9e8f7a6b54c3d2e10", name: "Linux build box", os: "linux", lagH: 30 },
];

// [email, org, alias, 5-hour now, week start, week now, machine indexes]
const ACCOUNTS: [string, string, string | null, number, number, number, number[]][] = [
  ["alex@acme.dev", "Acme", null, 62, 38, 71, [0, 1]],
  ["ops@northwind.io", "Northwind Ops", null, 88, 61, 93, [0, 2]],
  ["research@acme.dev", "Acme", "Research", 18, 12, 41, [1]],
  ["mia.tran@studio.vn", "Studio VN", null, 100, 80, 100, [0]],
  ["billing@northwind.io", "Northwind Ops", "Billing bot", 3, 2, 9, [2]],
  ["sam@kite.app", "Kite", null, 41, 20, 55, [0, 1]],
  ["night-shift@acme.dev", "Acme", "Night shift", 77, 52, 86, [1]],
  ["lee@personal.me", "Personal", null, 9, 4, 22, [0]],
  ["qa@kite.app", "Kite", "QA runner", 54, 30, 64, [2]],
  ["intern@acme.dev", "Acme", null, 27, 8, 33, [1]],
];

function account([email, org, alias]: (typeof ACCOUNTS)[number], i: number): SyncedAccount {
  return { email, organizationUuid: `org-${org.toLowerCase().replace(/\W+/g, "-")}`, organizationName: org, alias, priority: i + 1, disabled: email === "billing@northwind.io", threshold: null };
}

// [provider, name, alias, plan, signed in, machine indexes]
const TOOLS: [string, string, string | null, string | null, boolean, number[]][] = [
  ["codex", "alex@acme.dev", "Work", "plus", true, [0, 1]],
  ["codex", "API key …9f2c", null, null, true, [2]],
  ["gemini", "API key …x7Qa", "Vertex-free", null, true, [0]],
  ["antigravity", "nguyen.thi.minh-khai.long-address@northwind-operations.example", null, null, true, [1]],
  ["copilot", "alex-acme", null, "business", false, [0]],
];

const rosters = (now: number): Roster[] =>
  MACHINES.map((m, mi) => ({
    machineId: m.id,
    updatedAt: new Date((now - m.lagH * HOUR) * 1000).toISOString(),
    accounts: [
      ...ACCOUNTS.map(account).filter((_, i) => ACCOUNTS[i]![6].includes(mi)).map((a) => ({ ...a, id: `account/${a.email}`, provider: "claude", name: a.email, plan: null, signedIn: true })),
      ...TOOLS.filter((t) => t[5].includes(mi)).map(([provider, name, alias, plan, signedIn]) => ({ id: `provider-credential/${provider}-${name}`, provider, name, email: name.includes("@") ? name : null, organizationUuid: null, organizationName: null, alias, plan, signedIn })),
    ],
  }));

export function synced(now: number): Synced {
  const usage: UsageSync[] = MACHINES.map((m, mi) => {
    const quota: UsageSync["quota"] = [];
    const days: UsageSyncDay[] = [];
    ACCOUNTS.forEach(([email, , , five, weekFrom, weekTo, on], ai) => {
      if (!on.includes(mi)) return;
      const last = now - m.lagH * HOUR - ai * 0.3 * HOUR;
      // A reading every six hours over the week, climbing from weekFrom to weekTo with some wobble.
      for (let k = 28; k >= 0; k--) {
        const at = Math.round(last - k * 6 * HOUR);
        // The week reading is a function of time, so two machines reading the same account agree.
        const t = Math.max(0, Math.min(1, 1 - (now - at) / (7 * 86_400)));
        const wobble = Math.sin(ai * 1.7 + t * 9) * 2;
        const week = Math.max(0, Math.min(100, weekFrom + (weekTo - weekFrom) * t + (k ? wobble : 0)));
        quota.push({ at, account: email, fiveHourPct: k === 0 ? five : Math.max(0, five - k * 3), sevenDayPct: Math.round(week) });
      }
      for (let d = 0; d < 14; d++) {
        const day = new Date((now - d * 86_400) * 1000).toISOString().slice(0, 10);
        const scale = (ai + 2) * (mi + 1) * 1_000_000;
        days.push({ day, account: email, model: d % 3 ? "claude-sonnet-4-5" : "claude-opus-4-1", replies: 40 + ai * 7 + d, input: scale * 0.4, output: scale * 0.15, cacheRead: scale * 4, cacheWrite5m: scale * 0.3, cacheWrite1h: scale * 0.1 });
      }
    });
    return { schema: 1, machineId: m.id, month: new Date(now * 1000).toISOString().slice(0, 7), updatedAt: new Date((now - m.lagH * HOUR) * 1000).toISOString(), days, quota };
  });
  return {
    accounts: ACCOUNTS.map(account),
    rosters: rosters(now),
    named: [],
    mascotStyles: {},
    usage,
    profiles: [
      { objectKey: "p-work", name: "work", bytes: 18_432, pushedAt: now - 3 * 86_400 },
      { objectKey: "p-oss", name: "open-source", bytes: 9_216, pushedAt: now - 12 * 86_400 },
    ],
    skipped: 0,
  };
}

const iso = (s: number) => new Date(s * 1000).toISOString();

export function consents(now: number): Consent[] {
  const granted = (purpose: Consent["purpose"]): Consent => ({ purpose, granted: true, version: "2026-11", at: iso(now - 20 * 86_400), history: [{ action: "grant", version: "2026-11", at: iso(now - 20 * 86_400), source: "macos" }] });
  return [granted("sync"), granted("machines"), { purpose: "mail_releases", granted: false, version: null, at: null, history: [] }];
}

export function machines(now: number): HaryxMachine[] {
  return MACHINES.map((m, i) => ({ machineId: m.id, name: m.name, os: m.os, version: "0.5.2", lastSeenAt: iso(now - m.lagH * HOUR), isThisMachine: false, signedIn: i < 2, sessionId: `s-${i}` }));
}

export const serverProfiles = (now: number): ServerProfile[] => [
  { name: "p-work", bytes: 18_432, updatedAt: iso(now - 3 * 86_400) },
  { name: "p-oss", bytes: 9_216, updatedAt: iso(now - 12 * 86_400) },
];

export const teams: TeamList = {
  teams: [{ teamId: "t-acme", name: "Acme platform", role: "admin", status: "active", epoch: 3, memberCount: 4 }],
  invites: [],
};

export function team(now: number): TeamDetail {
  const member = (userId: string, label: string, role: "admin" | "member", status: "active" | "pending", days: number) => ({ userId, label, role, status, recipient: status === "active" ? "age1example" : null, fingerprint: status === "active" ? "SHA256:3f9a…c21" : null, joinedAt: iso(now - days * 86_400), hasKey: status === "active" });
  return {
    teamId: "t-acme", name: "Acme platform", epoch: 3, role: "admin",
    members: [member("me", "Alex (you)", "admin", "active", 40), member("u2", "Mia Tran", "member", "active", 21), member("u3", "Sam Okafor", "member", "active", 9), member("u4", "Lee Park", "member", "pending", 1)],
    invites: [{ inviteId: "i-1", email: "jordan@acme.dev", expiresAt: iso(now + 5 * 86_400), maxUses: 1, uses: 0 }],
  };
}
