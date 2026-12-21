// Second brain (`haryx brain status --json`, contract packages/contracts/haryx/brain-status.json):
// decoding and the words the page and the flyout row show. Same strings as macOS.

import { agentName } from "./agentInventory";
import { relativeTime } from "./text";
import type { ScheduleWhen } from "./brainWorkflowRuns";

export type BrainState = "synced" | "syncing" | "conflict" | "paused" | "error" | "not-configured";
export type BrainAuth = "wecoap" | "gh" | "token" | "none";
export type BrainObsidian = "registered" | "not-registered" | "not-installed";
export type BrainErrorKind = "auth" | "lfs-quota" | "git-missing" | "lfs-missing" | "network" | "too-large" | "other";

/** A file the sync left out (`skippedFiles[]`): it stays on this machine. */
export interface BrainSkippedFile {
  path: string;
  /** 0 when not known. */
  bytes: number;
  /** `too-large`, `too-large-for-lfs`, `unreadable` or `notion-link`; others read as given. */
  reason: string;
}

export interface BrainStatus {
  configured: boolean;
  path: string | null;
  repo: string | null;
  branch: string | null;
  state: BrainState;
  lastSyncAt: string | null;
  ahead: number;
  behind: number;
  conflicts: string[];
  /** When the current conflict began (ISO time), or null. */
  conflictSince: string | null;
  auth: BrainAuth;
  schedule: "on" | "off";
  agentsLinked: string[];
  agentsSkipped: { agent: string; reason: string }[];
  lfsBytes: number;
  obsidian: BrainObsidian;
  failedSyncs: number;
  error: { kind: BrainErrorKind; message: string } | null;
  /** Files the last sync left out; empty from a CLI older than the field. */
  skippedFiles: BrainSkippedFile[];
  /** Notion kept in step with the vault (src/lib/brainConnections.ts). */
  connections: BrainConnections;
}

export type BrainService = "notion";

/** `connections.<service>` in the contract. */
export interface BrainConnection {
  connected: boolean;
  root: string | null;
  machine: string | null;
  runsHere: boolean;
  hasToken: boolean;
  /** `synced`, `importing`, `error`, `waiting` (runs on another machine) or `off`. */
  state: string;
  lastSyncAt: string | null;
  pages: number;
  pullOnly: string[];
  error: string | null;
  /** Notion files not copied into the vault. */
  skippedFiles: BrainSkippedFile[];
}
export type BrainConnections = Record<BrainService, BrainConnection>;

/** The commands the backend runs (`src-tauri/src/brain.rs` `BrainAction`); nothing else reaches the CLI. */
export type BrainAction =
  | { action: "status" | "sync" | "open" | "pause" | "resume" | "authWecoap" }
  | { action: "init"; path: string; repo: string | null }
  | { action: "move"; path: string }
  | { action: "disconnect" }
  | { action: "schedule" | "agents"; on: boolean }
  | { action: "authToken"; token: string }
  | { action: "authList" | "repos" }
  | { action: "authUse"; way: SignInWay }
  | { action: "connect"; service: BrainService; token: string; root: string | null }
  | { action: "disconnectService" | "runHere"; service: BrainService }
  | { action: "workflowList" }
  | { action: "workflowAdd"; preset: string }
  | { action: "workflowApply"; name: string; sha: string }
  | { action: "workflowDiff"; name: string }
  | { action: "workflowRemove"; name: string; delete: boolean }
  | { action: "workflowGenerate"; provider: string; name: string; description: string; replace: boolean }
  | { action: "workflowRun"; name: string; provider: string | null }
  | { action: "workflowSchedule"; name: string; schedule: ScheduleWhen | null };

export type SignInWay = "auto" | "wecoap" | "gh" | "token";

/** `haryx brain auth --list --json` (contract brain-auth-list.json). */
export interface BrainSignIn {
  way: Exclude<SignInWay, "auto">;
  available: boolean;
  login: string | null;
  error: string | null;
}
export interface BrainSignIns {
  chosen: SignInWay;
  ways: BrainSignIn[];
}

/** `haryx brain repos --json` (contract brain-repos.json). */
export interface BrainRepo {
  name: string;
  url: string;
}

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" ? (v as Obj) : {});
const str = (v: unknown): string | null => (typeof v === "string" ? v : null);
const num = (v: unknown): number => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const strs = (v: unknown): string[] => (Array.isArray(v) ? v.filter((s): s is string => typeof s === "string") : []);
const oneOf = <T extends string>(v: unknown, all: readonly T[], fallback: T): T => (all.includes(v as T) ? (v as T) : fallback);

const STATES = ["synced", "syncing", "conflict", "paused", "error", "not-configured"] as const;
const AUTHS = ["wecoap", "gh", "token", "none"] as const;
const OBSIDIAN = ["registered", "not-registered", "not-installed"] as const;
const KINDS = ["auth", "lfs-quota", "git-missing", "lfs-missing", "network", "too-large", "other"] as const;

function parseSkipped(v: unknown): BrainSkippedFile[] {
  return (Array.isArray(v) ? v : [])
    .map(obj)
    .flatMap((f) => (str(f.path) ? [{ path: str(f.path)!, bytes: num(f.bytes), reason: str(f.reason) ?? "" }] : []));
}

export function parseBrainStatus(v: unknown): BrainStatus {
  const o = obj(v);
  const e = o.error == null ? null : obj(o.error);
  return {
    configured: o.configured === true,
    path: str(o.path),
    repo: str(o.repo),
    branch: str(o.branch),
    state: oneOf(o.state, STATES, "error"),
    lastSyncAt: str(o.lastSyncAt),
    ahead: num(o.ahead),
    behind: num(o.behind),
    conflicts: strs(o.conflicts),
    conflictSince: str(o.conflictSince),
    auth: oneOf(o.auth, AUTHS, "none"),
    schedule: o.schedule === "on" ? "on" : "off",
    agentsLinked: strs(o.agentsLinked),
    agentsSkipped: (Array.isArray(o.agentsSkipped) ? o.agentsSkipped : [])
      .map(obj)
      .flatMap((s) => (str(s.agent) ? [{ agent: str(s.agent)!, reason: str(s.reason) ?? "" }] : [])),
    lfsBytes: num(o.lfsBytes),
    obsidian: oneOf(o.obsidian, OBSIDIAN, "not-registered"),
    failedSyncs: num(o.failedSyncs),
    error: e ? { kind: oneOf(e.kind, KINDS, "other"), message: str(e.message) ?? "" } : null,
    skippedFiles: parseSkipped(o.skippedFiles),
    connections: {
      notion: parseConnection(obj(o.connections).notion),
    },
  };
}

/** A missing entry (a CLI older than connections) reads as not connected. */
function parseConnection(v: unknown): BrainConnection {
  const c = obj(v);
  return {
    connected: c.connected === true,
    root: str(c.root),
    machine: str(c.machine),
    runsHere: c.runsHere === true,
    hasToken: c.hasToken === true,
    state: str(c.state) ?? "off",
    lastSyncAt: str(c.lastSyncAt),
    pages: num(c.pages),
    pullOnly: strs(c.pullOnly),
    error: str(c.error),
    skippedFiles: parseSkipped(c.skippedFiles),
  };
}

const WAYS = ["wecoap", "gh", "token"] as const;

export function parseSignIns(v: unknown): BrainSignIns {
  const o = obj(v);
  return {
    chosen: oneOf(o.chosen, [...WAYS, "auto"] as const, "auto"),
    ways: (Array.isArray(o.ways) ? o.ways : [])
      .map(obj)
      .flatMap((w) =>
        WAYS.includes(w.way as (typeof WAYS)[number])
          ? [{ way: w.way as BrainSignIn["way"], available: w.available === true, login: str(w.login), error: str(w.error) }]
          : [],
      ),
  };
}

export function parseRepos(v: unknown): BrainRepo[] {
  const repos = obj(v).repos;
  return (Array.isArray(repos) ? repos : [])
    .map(obj)
    .flatMap((r) => (str(r.name) && str(r.url) ? [{ name: str(r.name)!, url: str(r.url)! }] : []));
}

/** One sign-in in the picker: "GitHub CLI (gh) · octocat". Same words as macOS. */
export function signInLabel(w: BrainSignIn): string {
  return w.login ? `${authLabel(w.way)} · ${w.login}` : authLabel(w.way);
}

/** Why GitHub turned the sign-in in use down, or null. */
export function signInProblem(list: BrainSignIns, current: BrainAuth): string | null {
  return list.ways.find((w) => w.way === current)?.error ?? null;
}

export const BRAIN_TAGLINE = "Keep an Obsidian vault in a private GitHub repository, synced on every machine.";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** Background sync runs every 2 minutes after the last sync. */
const SYNC_EVERY_MS = 2 * MINUTE;
/** Under this many bytes the attachments read "Under 0.1 MB". */
const LFS_SMALL = 100_000;
/** Linked agents named in the caption before " and N more". */
const AGENTS_SHOWN = 3;

/** The state chip (no ellipsis). */
export function stateLabel(state: BrainState): string {
  return { synced: "Synced", syncing: "Syncing", conflict: "Conflict", paused: "Paused", error: "Error", "not-configured": "Not set up" }[state];
}

/** "owner/name" for a GitHub URL; anything else as given. */
export function repoLabel(repo: string | null): string {
  if (!repo) return "";
  const m = /^(?:https?:\/\/github\.com\/|git@github\.com:)([^/]+\/[^/]+?)(?:\.git)?\/?$/.exec(repo.trim());
  return m?.[1] ?? repo;
}

/** The repository's page, only for a github.com repository whose owner and name are plain words
 *  (the backend opens nothing else); null otherwise. */
export function repoUrl(repo: string | null): string | null {
  if (!repo || !/^(?:https?:\/\/github\.com\/|git@github\.com:)/.test(repo.trim())) return null;
  const label = repoLabel(repo);
  return /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(label) ? `https://github.com/${label}` : null;
}

/** "2 min ago", or "never". */
export function lastSyncText(at: string | null, now: number): string {
  const t = at ? Date.parse(at) : NaN;
  return Number.isFinite(t) ? relativeTime(t, now) : "never";
}

const notes = (n: number): string => `${n} ${n === 1 ? "note" : "notes"}`;

/** The header's reading, after the chip: "Synced 2 min ago", "Conflict in 1 note", "Sync failed"… */
export function syncPhrase(s: Pick<BrainStatus, "lastSyncAt">, now: number): string {
  return s.lastSyncAt ? `Last sync ${lastSyncText(s.lastSyncAt, now)}` : "Not synced yet";
}

/** When the next background sync comes: off, paused, or 2 minutes after the last one. */
export function schedulePhrase(s: Pick<BrainStatus, "state" | "schedule" | "lastSyncAt">, now: number): string {
  if (s.schedule === "on" && s.state === "error") return "Retrying every 2 minutes";
  if (s.schedule === "off") return "Background sync off";
  if (s.state === "paused") return "Nothing syncs while paused";
  const last = s.lastSyncAt ? Date.parse(s.lastSyncAt) : NaN;
  const left = last + SYNC_EVERY_MS - now;
  if (!Number.isFinite(left) || left <= 0) return "Next sync any moment";
  if (left < MINUTE) return "Next sync in under a minute";
  return `Next sync in about ${Math.round(left / MINUTE)} min`;
}

/** "2 to send · 0 to receive", or null when both are zero. */
export function aheadBehindText(s: Pick<BrainStatus, "ahead" | "behind">): string | null {
  return s.ahead || s.behind ? `${s.ahead} to send · ${s.behind} to receive` : null;
}

/** The header's second line: the schedule, then what is waiting when anything is. */
export function scheduleLine(s: BrainStatus, now: number): string {
  const schedule = schedulePhrase(s, now);
  const counts = aheadBehindText(s);
  if (counts) return `${schedule} · ${counts}`;
  return s.state === "synced" ? `${schedule} · Up to date` : schedule;
}

/** How long pushes have been held: "under a minute", "5 min", "2 hr", "1 day", "3 days". */
export function heldFor(since: string, now: number): string {
  const ms = Math.max(0, now - Date.parse(since));
  if (ms < MINUTE) return "under a minute";
  if (ms < HOUR) return `${Math.round(ms / MINUTE)} min`;
  if (ms < DAY) return `${Math.round(ms / HOUR)} hr`;
  const days = Math.round(ms / DAY);
  return days === 1 ? "1 day" : `${days} days`;
}

/** The conflicts block's title: "Conflict in 1 note · pushes held for 34 min". */
export function conflictTitle(s: Pick<BrainStatus, "conflicts" | "conflictSince">, now: number): string {
  const title = `Conflict in ${notes(s.conflicts.length)}`;
  const since = s.conflictSince && Number.isFinite(Date.parse(s.conflictSince)) ? s.conflictSince : null;
  return since ? `${title} · pushes held for ${heldFor(since, now)}` : title;
}

/** The error block's headline, by kind. */
export function errorHeadline(kind: BrainErrorKind): string {
  return {
    auth: "GitHub refused the sign-in",
    "lfs-quota": "Git LFS storage is full",
    "git-missing": "Git isn't installed",
    "lfs-missing": "Git LFS isn't installed",
    network: "Couldn't reach GitHub",
    "too-large": "GitHub refused a file over 100 MB",
    other: "The last sync failed",
  }[kind];
}

/** "Failed 3 times in a row.", from the second failure on; null before. */
export function failedCaption(failedSyncs: number): string | null {
  return failedSyncs >= 2 ? `Failed ${failedSyncs} times in a row.` : null;
}

export function authLabel(auth: BrainAuth): string {
  return { wecoap: "WeCoAp GitHub link", gh: "GitHub CLI (gh)", token: "Token kept by HaryX", none: "Not signed in" }[auth];
}

/** "52.4 MB in Git LFS" (decimal units, one decimal, as macOS's file sizes); "None yet" at zero. */
export function lfsText(bytes: number): string {
  if (bytes <= 0) return "None yet";
  if (bytes < LFS_SMALL) return "Under 0.1 MB in Git LFS";
  return `${(bytes / 1e6).toFixed(1)} MB in Git LFS`;
}

/** Link AI agents' caption: what it does while off; the linked agents' names, up to three, while on. */
export function agentsCaption(linked: string[]): string {
  if (!linked.length) return "Tells your AI agents where the vault is and how to write to it.";
  const names = linked.map(agentName);
  const shown = names.slice(0, AGENTS_SHOWN).join(", ");
  return names.length > AGENTS_SHOWN ? `${shown} and ${names.length - AGENTS_SHOWN} more` : shown;
}

/** Every linked agent by name, for the caption's tooltip. */
export function agentsTitle(linked: string[]): string {
  return linked.map(agentName).join(", ");
}

/** One skipped agent's line: "Cursor skipped: cannot write …". */
export function skippedText(s: { agent: string; reason: string }): string {
  return `${agentName(s.agent)} skipped: ${s.reason}`;
}

/** The flyout row's state words. */
export function flyoutStateText(s: BrainStatus, now: number): string {
  switch (s.state) {
    case "syncing":
      return "Syncing";
    case "conflict":
      return `Conflict in ${notes(s.conflicts.length)} · pushes held`;
    case "paused":
      return "Paused";
    case "error":
      return "Sync failed";
    default:
      return s.lastSyncAt ? `Synced ${lastSyncText(s.lastSyncAt, now)}` : "Not synced yet";
  }
}

/** Open in Obsidian, or Get Obsidian when it is not installed (`brain open` then opens the download page). */
export function obsidianButton(o: BrainObsidian): string {
  return o === "not-installed" ? "Get Obsidian" : "Open in Obsidian";
}

/** The error block's one fix, by kind: a link to open, the sign-in options, or Sync now. */
export type BrainFix = { kind: "link"; label: string; url: string } | { kind: "signIn" } | { kind: "sync" };

export function errorFix(kind: BrainErrorKind): BrainFix {
  switch (kind) {
    case "auth":
      return { kind: "signIn" };
    case "git-missing":
      return { kind: "link", label: "How to install", url: "https://git-scm.com/downloads" };
    case "lfs-missing":
      return { kind: "link", label: "How to install", url: "https://git-lfs.com" };
    case "lfs-quota":
      return { kind: "link", label: "Manage storage", url: "https://github.com/settings/billing" };
    default:
      return { kind: "sync" };
  }
}

/** The setup's three steps, in order. */
export interface SetupSteps {
  signedIn: boolean;
  repo: boolean;
  folder: boolean;
}

export function setupSteps(auth: BrainAuth, syncedRepo: string | null, repoField: string, folder: string): SetupSteps {
  return { signedIn: auth !== "none", repo: !!syncedRepo || repoShapeOk(repoField), folder: folder !== "" };
}

/** The repository field holds `owner/name` or an https:// URL (what `haryx brain init` takes). */
export function repoShapeOk(repo: string): boolean {
  const r = repo.trim();
  if (r.startsWith("https://")) return r.length > "https://".length;
  return /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(r);
}

/** The guide's Second brain section, and GitHub's page for a new fine-grained token. */
export const BRAIN_GUIDE_URL = "https://haryx.wecoap.com/docs/guide/#second-brain";
export const NEW_TOKEN_URL = "https://github.com/settings/personal-access-tokens/new";

/** Why Set up is disabled: the first step not done, or null once all three are. */
export function setupMissing(steps: SetupSteps): string | null {
  if (!steps.signedIn) return "Sign in to GitHub first.";
  if (!steps.repo) return "Enter the repository.";
  if (!steps.folder) return "Choose a folder.";
  return null;
}

/** The vault's skipped files, then Notion's. */
export function allSkippedFiles(s: Pick<BrainStatus, "skippedFiles" | "connections">): BrainSkippedFile[] {
  return [...s.skippedFiles, ...s.connections.notion.skippedFiles];
}

/** "video.mov (150.0 MB)", or the bare path when the size is not known (as macOS). */
export function skippedName(f: BrainSkippedFile): string {
  return f.bytes > 0 ? `${f.path} (${(f.bytes / 1_000_000).toFixed(1)} MB)` : f.path;
}

/** Why a file was left out, and what follows from it (as macOS and `haryx brain status`). */
export function skippedReason(reason: string): string {
  switch (reason) {
    case "too-large":
      return "Over GitHub's 100 MB limit for a file, so it stays on this machine. Store its type in Git LFS (.gitattributes) or move it out of the vault.";
    case "too-large-for-lfs":
      return "Over Git LFS's 2 GB limit for a file, so it stays on this machine.";
    case "unreadable":
      return "Git can't read it (permissions or a locked file).";
    case "notion-link":
      return "Not copied from Notion; the note keeps Notion's link, which expires within the hour.";
    default:
      return "Left out of the sync.";
  }
}
