// Teams: an admin shares setup-token and API-key accounts with members, as the `haryx team …`
// commands report them (packages/contracts/haryx/{team-list,team-show}.json). The macOS app reads
// the same (`apps/macos/Sources/HaryXCore/Team.swift`); change the words in both.
import type { Account, CliFailure, SharedFrom } from "./types";
import { credentialLabel } from "./tide";

export type TeamRole = "admin" | "member";
export type MemberStatus = "active" | "pending";
export type ShareKind = "setup-token" | "api-key";
export type ShareScope = "all" | "members";

export interface TeamSummary {
  teamId: string;
  name: string;
  role: TeamRole;
  status: MemberStatus;
  epoch: number;
  memberCount: number;
}

/** An open email invite for the signed-in user. */
export interface PendingInvite {
  inviteId: string;
  teamId: string;
  teamName: string;
  invitedBy: string;
  expiresAt: string | null;
}

/** `haryx team list --json`. */
export interface TeamList {
  fingerprint: string | null;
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
  joinedAt: string | null;
  hasKey: boolean;
}

/** An open invite, as admins see it in `team show`. */
export interface TeamInvite {
  inviteId: string;
  email: string | null;
  expiresAt: string | null;
  maxUses: number | null;
  uses: number | null;
}

/** A shared account; `members` holds the user ids that have a copy. */
export interface TeamShare {
  shareId: string;
  email: string;
  kind: ShareKind;
  scope: ShareScope;
  members: string[];
}

/** `haryx team show --json`. */
export interface TeamDetail {
  teamId: string;
  name: string;
  epoch: number;
  role: TeamRole;
  /** Your userId in this team. */
  myUserId: string | null;
  members: TeamMember[];
  invites: TeamInvite[];
  shares: TeamShare[];
}

/** `haryx team invite --json`: `code` and `link` are given only here. */
export interface InviteCreated {
  inviteId: string;
  code: string | null;
  link: string | null;
  email: string | null;
  expiresAt: string | null;
  /** The server sent the invite mail; false means the link is for the admin to pass on. */
  emailed: boolean;
}

/** `haryx team join --json`. */
export interface JoinResult {
  teamId: string;
  name: string;
  status: MemberStatus;
}

/** The commands the backend runs (`src-tauri/src/team.rs` `TeamAction`); nothing else reaches the CLI. */
export type TeamAction =
  | { action: "list" }
  | { action: "show"; team: string }
  | { action: "create"; name: string; label: string }
  | { action: "invite"; team: string; email: string | null }
  | { action: "revokeInvite"; team: string; invite: string }
  | { action: "join"; code: string; label: string }
  | { action: "approve" | "remove"; team: string; member: string }
  | { action: "role"; team: string; member: string; admin: boolean }
  | { action: "leave" | "delete"; team: string }
  | { action: "rename"; team: string; name: string }
  | { action: "share"; team: string; account: string; to: string[]; acceptRisk: boolean }
  | { action: "unshare"; team: string; account: string; from: string | null }
  | { action: "rotate"; team: string; account: string };

/** A failed command's answer (`{"ok": false, code, message}`), or null for a success. */
export function teamFailure(v: unknown): CliFailure | null {
  const o = obj(v);
  if (o.ok !== false) return null;
  return { ok: false, code: str(o.code) ?? "local", message: str(o.message) ?? "" };
}

// ---- parsing: every field may be missing or odd; a newer CLI may add fields ----

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" && !Array.isArray(v) ? (v as Obj) : {});
const str = (v: unknown): string | null => (typeof v === "string" ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const role = (v: unknown): TeamRole => (v === "admin" ? "admin" : "member");
const status = (v: unknown): MemberStatus => (v === "active" ? "active" : "pending");

/** Items with every required string; the rest are dropped rather than shown half-empty. */
function each<T>(v: unknown, read: (o: Obj) => T | null): T[] {
  return arr(v).flatMap((x) => {
    const item = read(obj(x));
    return item ? [item] : [];
  });
}

function summary(o: Obj): TeamSummary | null {
  const teamId = str(o.teamId);
  const name = str(o.name);
  if (!teamId || name == null) return null;
  return { teamId, name, role: role(o.role), status: status(o.status), epoch: num(o.epoch) ?? 0, memberCount: num(o.memberCount) ?? 0 };
}

function pendingInvite(o: Obj): PendingInvite | null {
  const inviteId = str(o.inviteId);
  const teamId = str(o.teamId);
  if (!inviteId || !teamId) return null;
  return { inviteId, teamId, teamName: str(o.teamName) ?? "", invitedBy: str(o.invitedBy) ?? "", expiresAt: str(o.expiresAt) };
}

export function parseTeamList(v: unknown): TeamList {
  const o = obj(v);
  return { fingerprint: str(o.fingerprint), teams: each(o.teams, summary), invites: each(o.invites, pendingInvite) };
}

function member(o: Obj): TeamMember | null {
  const userId = str(o.userId);
  if (!userId) return null;
  return {
    userId,
    label: str(o.label) ?? "",
    role: role(o.role),
    status: status(o.status),
    recipient: str(o.recipient),
    fingerprint: str(o.fingerprint),
    joinedAt: str(o.joinedAt),
    hasKey: o.hasKey === true,
  };
}

function invite(o: Obj): TeamInvite | null {
  const inviteId = str(o.inviteId);
  if (!inviteId) return null;
  return { inviteId, email: str(o.email), expiresAt: str(o.expiresAt), maxUses: num(o.maxUses), uses: num(o.uses) };
}

function share(o: Obj): TeamShare | null {
  const shareId = str(o.shareId);
  const email = str(o.email);
  if (!shareId || !email) return null;
  return {
    shareId,
    email,
    kind: o.kind === "api-key" ? "api-key" : "setup-token",
    scope: o.scope === "members" ? "members" : "all",
    members: arr(o.members).filter((m): m is string => typeof m === "string"),
  };
}

export function parseTeamDetail(v: unknown): TeamDetail | null {
  const o = obj(v);
  const teamId = str(o.teamId);
  if (!teamId) return null;
  return {
    teamId,
    name: str(o.name) ?? "",
    epoch: num(o.epoch) ?? 0,
    role: role(o.role),
    myUserId: str(o.myUserId) ?? null,
    members: each(o.members, member),
    invites: each(o.invites, invite),
    shares: each(o.shares, share),
  };
}

export function parseInviteCreated(v: unknown): InviteCreated | null {
  const o = obj(v);
  const inviteId = str(o.inviteId);
  if (!inviteId) return null;
  return { inviteId, code: str(o.code), link: str(o.link), email: str(o.email), expiresAt: str(o.expiresAt), emailed: o.emailed === true };
}

export function parseJoinResult(v: unknown): JoinResult | null {
  const o = obj(v);
  const teamId = str(o.teamId);
  if (!teamId) return null;
  return { teamId, name: str(o.name) ?? "", status: status(o.status) };
}

/** `shared` on a `list --json` account: `null`, or all three strings. */
export function parseShared(v: unknown): SharedFrom | null {
  const o = obj(v);
  const teamId = str(o.teamId);
  const teamName = str(o.teamName);
  const sharedBy = str(o.sharedBy);
  return teamId && teamName != null && sharedBy != null ? { teamId, teamName, sharedBy } : null;
}

// ---- what the UI decides from them ----

/** The account card badge. */
export function sharedBadge(s: SharedFrom): string {
  return `Shared by ${s.sharedBy} · ${s.teamName}`;
}

export function isShared(a: Account): boolean {
  return parseShared(a.shared) != null;
}

/** Setup-token and API-key slots of your own are the only ones a team admin can share. */
export function isShareable(a: Account): boolean {
  return !isShared(a) && credentialLabel(a) != null;
}

export function isSetupToken(a: Account): boolean {
  return credentialLabel(a) === "Setup token";
}

/** Teams you can share into: active admin memberships. */
export function adminTeams(list: TeamList): TeamSummary[] {
  return list.teams.filter((t) => t.role === "admin" && t.status === "active");
}

/** The members a share reaches, by label, for the shares list. */
export function holderNames(team: TeamDetail, s: TeamShare): string {
  if (s.scope === "all") return "Everyone";
  const names = s.members.map((id) => team.members.find((m) => m.userId === id)?.label ?? id.slice(0, 8));
  return names.length > 0 ? names.join(", ") : "No one";
}

/** Whether the team would be left without an admin if this member stepped down or left. */
/** You, in the team: the member with `myUserId` (older answers: the member with your fingerprint). */
export function findMe(team: TeamDetail, fingerprint: string | null): TeamMember | null {
  if (team.myUserId) return team.members.find((m) => m.userId === team.myUserId) ?? null;
  if (!fingerprint) return null;
  const fp = normalizedFingerprint(fingerprint);
  return team.members.find((m) => m.fingerprint != null && normalizedFingerprint(m.fingerprint) === fp) ?? null;
}

/** Members a share can go to: active, and not you. */
export function shareCandidates(team: TeamDetail): TeamMember[] {
  return team.members.filter((m) => m.status === "active" && m.userId !== team.myUserId);
}

/** Whether a share had reached this member (so removing them calls for Rotate). */
export function sharesHeldBy(team: TeamDetail, userId: string): TeamShare[] {
  const active = team.members.some((m) => m.userId === userId && m.status === "active");
  return team.shares.filter((s) => s.members.includes(userId) || (s.scope === "all" && active));
}

export function isLastAdmin(team: TeamDetail, userId: string): boolean {
  const admins = team.members.filter((m) => m.role === "admin" && m.status === "active");
  return admins.length === 1 && admins[0]?.userId === userId;
}

// ---- fingerprints ----

/** First 16 hex chars of SHA-256 over the recipient string, in four groups of four. */
export async function fingerprintOf(recipient: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(recipient));
  const hex = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("").slice(0, 16);
  return hex.match(/.{4}/g)!.join(" ");
}

const normalizedFingerprint = (s: string) => s.toLowerCase().replace(/\s+/g, "");

/** What to show for a member, and whether the server's stored value disagrees with the recipient
 * (a swapped recipient). The computed value is shown when there is a recipient. */
export async function checkFingerprint(m: TeamMember): Promise<{ shown: string | null; matches: boolean }> {
  if (!m.recipient) return { shown: m.fingerprint, matches: true };
  const computed = await fingerprintOf(m.recipient);
  return { shown: computed, matches: m.fingerprint == null || normalizedFingerprint(m.fingerprint) === normalizedFingerprint(computed) };
}

// ---- words ----

/** Plain messages for the team commands' error codes. Unknown codes keep the CLI's own message. */
export function teamErrorMessage(f: Pick<CliFailure, "code" | "message">): string {
  switch (f.code) {
    case "not_in_team":
      return "You're not in that team any more.";
    case "team_ambiguous":
      return "You're in more than one team. Pick one first.";
    case "not_admin":
      return "Only a team admin can do that.";
    case "terms_unconfirmed":
      return "Sharing a setup token needs you to accept the risk first.";
    case "not_token_account":
      return "Only setup-token and API-key accounts can be shared. Browser logins stay on this PC.";
    case "shared_read_only":
      return "This account was shared with you, so its token and email can't be changed here.";
    case "sync_locked":
    case "no_recipient":
      return "Unlock sync first";
    case "invite_invalid":
      return "That invite isn't valid. It may have expired, been used up or revoked, or be for another email.";
    case "already_member":
      return "You're already in that team.";
    case "last_admin":
      return "A team needs at least one admin. Make someone else admin first.";
    case "limit":
      return "That would go over the team limit.";
    case "consent_required":
      return "Turn on sync for your HaryX account first.";
    case "not_signed_in":
      return "Sign in to HaryX first.";
    default:
      return f.message || "Something went wrong.";
  }
}

export const SHARE_TERMS_TITLE = "Share a personal Claude subscription?";
export const SHARE_TERMS_MESSAGE =
  "Anthropic's Consumer Terms treat a Pro or Max account as personal. Using its token from someone " +
  "else's machine can get the account suspended. HaryX doesn't block this, and the risk is yours.";
export const SHARE_TERMS_CONFIRM = "I understand and accept the risk";

export const REMOVE_ROTATE_TITLE = "Rotate the shared accounts?";
export function removeRotateMessage(label: string): string {
  return (
    `${label} may have copied a token while they held it. To cut them off for good, make a new setup ` +
    "token or API key for each shared account, put it on the account here, revoke the old one at " +
    "Anthropic, then choose Rotate under Shared accounts."
  );
}

export const FINGERPRINT_HELP =
  "Your fingerprint identifies your encryption key. When you join a team, read it to the admin " +
  "another way (in person, chat, call) so they can check it before approving you.";
