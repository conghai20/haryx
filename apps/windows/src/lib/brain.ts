// Second brain (`haryx brain status --json`, contract packages/contracts/haryx/brain-status.json):
// decoding and the words the page and the flyout row show. Same strings as macOS.

import { relativeTime } from "./text";

export type BrainState = "synced" | "syncing" | "conflict" | "paused" | "error" | "not-configured";
export type BrainAuth = "wecoap" | "gh" | "token" | "none";
export type BrainObsidian = "registered" | "not-registered" | "not-installed";
export type BrainErrorKind = "auth" | "lfs-quota" | "git-missing" | "lfs-missing" | "network" | "other";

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
  auth: BrainAuth;
  schedule: "on" | "off";
  agentsLinked: string[];
  agentsSkipped: { agent: string; reason: string }[];
  lfsBytes: number;
  obsidian: BrainObsidian;
  failedSyncs: number;
  error: { kind: BrainErrorKind; message: string } | null;
}

/** The commands the backend runs (`src-tauri/src/brain.rs` `BrainAction`); nothing else reaches the CLI. */
export type BrainAction =
  | { action: "status" | "sync" | "open" | "pause" | "resume" | "authWecoap" }
  | { action: "init"; path: string; repo: string | null }
  | { action: "schedule" | "agents"; on: boolean }
  | { action: "authToken"; token: string };

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" ? (v as Obj) : {});
const str = (v: unknown): string | null => (typeof v === "string" ? v : null);
const num = (v: unknown): number => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const strs = (v: unknown): string[] => (Array.isArray(v) ? v.filter((s): s is string => typeof s === "string") : []);
const oneOf = <T extends string>(v: unknown, all: readonly T[], fallback: T): T => (all.includes(v as T) ? (v as T) : fallback);

const STATES = ["synced", "syncing", "conflict", "paused", "error", "not-configured"] as const;
const AUTHS = ["wecoap", "gh", "token", "none"] as const;
const OBSIDIAN = ["registered", "not-registered", "not-installed"] as const;
const KINDS = ["auth", "lfs-quota", "git-missing", "lfs-missing", "network", "other"] as const;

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
  };
}

export const BRAIN_TAGLINE = "Keep an Obsidian vault in a private GitHub repository, synced on every machine.";

/** The state chip. */
export function stateLabel(state: BrainState): string {
  return { synced: "Synced", syncing: "Syncing…", conflict: "Conflict", paused: "Paused", error: "Error", "not-configured": "Not set up" }[state];
}

/** "owner/name" for a GitHub URL; anything else as given. */
export function repoLabel(repo: string | null): string {
  if (!repo) return "";
  const m = /^(?:https:\/\/github\.com\/|git@github\.com:)([^/]+\/[^/]+?)(?:\.git)?\/?$/.exec(repo.trim());
  return m?.[1] ?? repo;
}

/** "2 min ago", or "never". */
export function lastSyncText(at: string | null, now: number): string {
  const t = at ? Date.parse(at) : NaN;
  return Number.isFinite(t) ? relativeTime(t, now) : "never";
}

/** "2 to send · 0 to receive", or null when both are zero. */
export function aheadBehindText(s: Pick<BrainStatus, "ahead" | "behind">): string | null {
  return s.ahead || s.behind ? `${s.ahead} to send · ${s.behind} to receive` : null;
}

export function authLabel(auth: BrainAuth): string {
  return { wecoap: "WeCoAp GitHub", gh: "gh CLI", token: "Token kept by HaryX", none: "None" }[auth];
}

/** "52.4 MB in Git LFS" (decimal units, one decimal, as macOS's file sizes). */
export function lfsText(bytes: number): string {
  const units = ["bytes", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let u = 0;
  while (v >= 1000 && u < units.length - 1) {
    v /= 1000;
    u++;
  }
  const n = u === 0 ? String(v) : v.toFixed(1);
  return `${n} ${units[u]} in Git LFS`;
}

/** The linked agents' subtitle under Link AI agents. */
export function agentsCaption(linked: string[]): string {
  return linked.length ? `Linked: ${linked.join(", ")}` : "Tells your AI agents where the vault is and how to write to it.";
}

/** The flyout row's state words. */
export function flyoutStateText(s: BrainStatus, now: number): string {
  switch (s.state) {
    case "conflict":
      return `Conflict in ${s.conflicts.length} ${s.conflicts.length === 1 ? "note" : "notes"}`;
    case "paused":
      return "Paused";
    case "error":
      return "Sync failed";
    case "syncing":
      return "Syncing…";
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

/** Set up is enabled once a folder is chosen and, without a repository from another machine, one is typed. */
export function canSetUp(folder: string, repoField: string, syncedRepo: string | null): boolean {
  return folder.trim() !== "" && (syncedRepo != null || repoField.trim() !== "");
}
