// Team share, web side (docs/team-share-plan.md, "Contract"). The page lists teams, members,
// invites, approvals and the shared accounts. To name those it opens the team key with the sync
// key, and share labels with the team key (docs/team-shares-web-plan.md); it never opens a share
// body, which holds the token, and drops the bodies the server sends before keeping a share row.
import { ApiError } from "./api";
import { importSyncKey, openRow, type SyncKey } from "./rowcrypto";

export type TeamRole = "admin" | "member";
export type MemberStatus = "pending" | "active";

export interface TeamSummary {
  teamId: string;
  name: string;
  role: TeamRole;
  status: MemberStatus;
  epoch: number;
  memberCount: number;
}

/** An open email invite addressed to the caller's verified email. */
export interface PendingInvite {
  inviteId: string;
  teamId: string;
  teamName: string;
  invitedBy: string;
  expiresAt: string;
}

export interface TeamList {
  teams: TeamSummary[];
  invites: PendingInvite[];
}

export interface TeamMember {
  userId: string;
  label: string;
  role: TeamRole;
  status: MemberStatus;
  recipient: string | null;
  fingerprint: string | null;
  joinedAt: string;
  hasKey: boolean;
}

/** An invite as the team's admins see it (the code is never listed again). */
export interface TeamInvite {
  inviteId: string;
  email: string | null;
  expiresAt: string;
  maxUses: number;
  uses: number;
}

export interface TeamDetail {
  teamId: string;
  name: string;
  epoch: number;
  role: TeamRole;
  members: TeamMember[];
  invites?: TeamInvite[];
}

export interface NewInvite extends TeamInvite {
  code: string;
  link: string;
  emailed: boolean;
}

export interface InviteRequest {
  email?: string;
  expiresInDays?: number;
  maxUses?: number;
}

export type JoinTarget = { code: string } | { inviteId: string };

export interface JoinResult {
  teamId: string;
  name: string;
  status: MemberStatus;
}

type Request = <T>(path: string, init?: RequestInit) => Promise<T>;

const seg = encodeURIComponent;
const json = (method: string, body: unknown): RequestInit => ({ method, body: JSON.stringify(body) });

/** The team endpoints, over the app's request function (`createApi`). */
export function createTeamsApi(request: Request) {
  const team = (id: string) => `/teams/${seg(id)}`;
  const member = (id: string, user: string) => `${team(id)}/members/${seg(user)}`;
  return {
    list: () => request<TeamList>("/teams"),
    create: (name: string, label: string) => request<TeamDetail>("/teams", json("POST", { name, label })),
    get: (id: string) => request<TeamDetail>(team(id)),
    rename: (id: string, name: string) => request<void>(team(id), json("PATCH", { name })),
    remove: (id: string) => request<void>(team(id), { method: "DELETE" }),
    invite: (id: string, body: InviteRequest) => request<NewInvite>(`${team(id)}/invites`, json("POST", body)),
    revokeInvite: (id: string, inviteId: string) => request<void>(`${team(id)}/invites/${seg(inviteId)}`, { method: "DELETE" }),
    join: (target: JoinTarget, label: string) => request<JoinResult>("/teams/join", json("POST", { ...target, label })),
    approve: (id: string, user: string) => request<void>(`${member(id, user)}/approve`, { method: "POST" }),
    setRole: (id: string, user: string, role: TeamRole) => request<void>(member(id, user), json("PATCH", { role })),
    /** Remove a member (admin), or leave when `user` is the caller. */
    removeMember: (id: string, user: string) => request<void>(member(id, user), { method: "DELETE" }),
    /** The share rows the caller may see, without their bodies (a body holds a token). */
    shares: async (id: string): Promise<ShareRow[]> =>
      (await request<(ShareRow & { body?: string })[]>(`${team(id)}/shares`)).map(({ shareId, memberId, scope, version, updatedAt }) => ({ shareId, memberId, scope, version, updatedAt })),
    /** The caller's wrap of the team key; `null` when they have none (`no_key`). */
    myKey: async (id: string): Promise<WrappedKey | null> => {
      try {
        return await request<WrappedKey>(`${team(id)}/keys/me`);
      } catch (e) {
        if (e instanceof ApiError && e.code === "no_key") return null;
        throw e;
      }
    },
    shareLabels: (id: string) => request<LabelRow[]>(`${team(id)}/share-labels`),
  };
}

export type ShareScope = "all" | "members";

/** One member's row of a share, as kept here: never with its body. */
export interface ShareRow {
  shareId: string;
  memberId: string;
  scope: ShareScope;
  version: number;
  updatedAt: string;
}

export interface WrappedKey {
  epoch: number;
  wrapped: string;
}

/** `GET /teams/{team}/share-labels`: a label sealed to the team key of `epoch`. */
export interface LabelRow {
  shareId: string;
  label: string;
  epoch: number;
  version: number;
  updatedAt: string;
}

/** What a label opens to (Rust `team::shares::ShareLabel`). No token. */
export interface ShareLabel {
  v: number;
  shareId: string;
  kind: "setup-token" | "api-key";
  email: string;
  org: string | null;
  alias: string | null;
  sharedBy: string;
}

const text = (bytes: Uint8Array) => new TextDecoder("utf-8", { fatal: true }).decode(bytes);

/** The team key, opened with the sync key. `null`: wrapped for another key, or not a key. */
export async function openTeamKey(syncKey: SyncKey, wrapped: string): Promise<SyncKey | null> {
  const plain = await openRow(syncKey, wrapped);
  if (!plain) return null;
  try {
    return await importSyncKey(text(plain));
  } catch {
    return null;
  }
}

/** A label opened with the team key of `epoch`. `null`: another epoch's, another share's, or unreadable. */
export async function openLabel(teamKey: SyncKey, epoch: number, row: LabelRow): Promise<ShareLabel | null> {
  if (row.epoch !== epoch) return null;
  const plain = await openRow(teamKey, row.label);
  if (!plain) return null;
  try {
    const l = JSON.parse(text(plain)) as ShareLabel;
    const ok = l?.v === 1 && l.shareId === row.shareId && typeof l.email === "string" && (l.kind === "setup-token" || l.kind === "api-key");
    return ok ? l : null;
  } catch {
    return null;
  }
}

/**
 * The labels of a team the caller can open, by share id: the team key comes from the caller's wrap,
 * opened with the sync key, and is used for this call only. No key or no wrap: no labels.
 */
export async function teamLabels(api: Pick<TeamsApi, "myKey" | "shareLabels">, teamId: string, syncKey: SyncKey): Promise<Map<string, ShareLabel>> {
  const key = await api.myKey(teamId);
  const teamKey = key && (await openTeamKey(syncKey, key.wrapped));
  if (!key || !teamKey) return new Map();
  const rows = await api.shareLabels(teamId);
  const opened = await Promise.all(rows.map(async (r) => [r.shareId, await openLabel(teamKey, key.epoch, r)] as const));
  return new Map(opened.filter((e): e is readonly [string, ShareLabel] => e[1] !== null));
}

/** A share as the Windows app's team helpers take it (`@win/lib/team`), from its rows. */
export interface SharedAccount {
  shareId: string;
  scope: ShareScope;
  /** The user ids holding a row: every holder for an admin, just the caller for a member. */
  members: string[];
}

export function sharedAccounts(rows: readonly ShareRow[]): SharedAccount[] {
  const byShare = new Map<string, SharedAccount>();
  for (const r of rows) {
    const a = byShare.get(r.shareId) ?? { shareId: r.shareId, scope: r.scope, members: [] };
    byShare.set(r.shareId, { ...a, scope: r.scope === "all" ? "all" : a.scope, members: [...a.members, r.memberId] });
  }
  return [...byShare.values()];
}

/** How a share is named: its alias, else its email; without a label, why there is no name. */
export function accountName(label: ShareLabel | undefined, unlocked: boolean): string {
  if (label) return label.alias?.trim() || label.email;
  return unlocked ? "An account shared before this version" : "A shared account";
}

export type TeamsApi = ReturnType<typeof createTeamsApi>;

/** First 16 hex chars of SHA-256 over the recipient string, as four groups of four. */
export async function fingerprint(recipient: string): Promise<string> {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(recipient)));
  const hex = [...digest.slice(0, 8)].map((b) => b.toString(16).padStart(2, "0")).join("");
  return hex.match(/.{4}/g)!.join(" ");
}

const normal = (fp: string) => fp.replace(/\s+/g, "").toLowerCase();

export type FingerprintCheck = { state: "ok"; value: string } | { state: "mismatch"; value: string; claimed: string } | { state: "missing" };

/** Recompute a member's fingerprint from their recipient; the server's value is only a claim. */
export async function checkFingerprint(m: Pick<TeamMember, "recipient" | "fingerprint">): Promise<FingerprintCheck> {
  if (!m.recipient) return { state: "missing" };
  const value = await fingerprint(m.recipient);
  if (m.fingerprint !== null && normal(m.fingerprint) !== normal(value)) return { state: "mismatch", value, claimed: m.fingerprint };
  return { state: "ok", value };
}

const CODE = /^[A-Za-z0-9_-]{4,128}$/;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/**
 * The join intent in a landing URL: `<base>join/<code>`, or `?invite=<inviteId>` (email invites)
 * on `<base>join` or the base itself. Anything else, or a malformed value, is no intent.
 */
export function parseJoinLink(pathname: string, search: string, base = "/platform/"): JoinTarget | null {
  const root = base.endsWith("/") ? base : `${base}/`;
  if (!pathname.startsWith(root) && pathname !== root.slice(0, -1)) return null;
  const rest = pathname.slice(root.length).replace(/\/+$/, "");
  const invite = new URLSearchParams(search).get("invite");
  if (invite !== null && (rest === "" || rest === "join")) return UUID.test(invite) ? { inviteId: invite.toLowerCase() } : null;
  const m = /^join\/([^/]+)$/.exec(rest);
  if (!m) return null;
  let code: string;
  try {
    code = decodeURIComponent(m[1] ?? "");
  } catch {
    return null;
  }
  return CODE.test(code) ? { code } : null;
}

/** True when the path is the join landing, even if its code or invite is malformed. */
export const isJoinPath = (pathname: string, base = "/platform/") => pathname.replace(/\/+$/, "").startsWith(`${base.replace(/\/+$/, "")}/join`);

export const INVITE_DAYS = { min: 1, max: 30, fallback: 7 } as const;
export const INVITE_USES = { min: 1, max: 50, fallback: 10 } as const;
/** The expiry and use counts the invite form offers; each inside the server's range (invites.go). */
export const INVITE_DAY_PRESETS = [1, 7, 14, 30] as const;
export const INVITE_USE_PRESETS = [1, 5, 10, 25, 50] as const;
const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

/** The invite request the form describes, or why it can't be sent. An email invite has one use. */
export function inviteRequest(form: { email: string; days: number; uses: number }): { ok: true; body: InviteRequest } | { ok: false; error: string } {
  const email = form.email.trim();
  if (email && !EMAIL.test(email)) return { ok: false, error: "Enter an email address, or leave it empty for a link." };
  const days = Math.trunc(form.days);
  if (!(days >= INVITE_DAYS.min && days <= INVITE_DAYS.max)) return { ok: false, error: `Expiry is ${INVITE_DAYS.min} to ${INVITE_DAYS.max} days.` };
  if (email) return { ok: true, body: { email, expiresInDays: days, maxUses: 1 } };
  const uses = Math.trunc(form.uses);
  if (!(uses >= INVITE_USES.min && uses <= INVITE_USES.max)) return { ok: false, error: `Uses are ${INVITE_USES.min} to ${INVITE_USES.max}.` };
  return { ok: true, body: { expiresInDays: days, maxUses: uses } };
}

const MESSAGES: Record<string, string> = {
  invite_invalid: "This invite can't be used. It may have expired, been used up or revoked, or be meant for another email address.",
  no_recipient:
    "Joining needs sync set up first: team shares are encrypted to your sync key. Open the HaryX app on your Mac or PC, turn on sync and set a sync passphrase, then come back to this link.",
  already_member: "You are already in this team.",
  limit: "A limit was reached: a team holds up to 20 members and you can be in up to 5 teams.",
  last_admin: "A team needs at least one admin. Make someone else admin first.",
  not_admin: "Only the team's admins can do this.",
  consent_required: "Teams need sync allowed in the Privacy center.",
};

/** One sentence for a failed team action. */
export function teamErrorMessage(e: unknown, fallback = "That didn't work. Try again."): string {
  if (e instanceof ApiError) {
    const known = e.code ? MESSAGES[e.code] : undefined;
    if (known) return known;
    if (e.kind === "consent_required") return MESSAGES.consent_required!;
    if (e.kind === "network") return "HaryX could not be reached. Check your connection and try again.";
    if (e.kind === "not_found") return "This team or member no longer exists.";
    if (e.kind === "forbidden") return MESSAGES.not_admin!;
  }
  return fallback;
}

export const errorCode = (e: unknown) => (e instanceof ApiError ? e.code : undefined);
