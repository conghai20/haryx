// Team share, web side (docs/team-share-plan.md, "Contract"). The page lists teams, members,
// invites and approvals; it never opens or shows share bodies or team keys in this release.
import { ApiError } from "./api";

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
  };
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
