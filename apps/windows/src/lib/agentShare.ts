// `haryx ai profile agents share`: give a coding agent the skills and MCP servers another agent has
// (packages/contracts/haryx/agent-share-plan.json). The app runs it twice: `--dry-run --json` for
// the preview, then the ticked names with `--yes`; `ai profile rollback <backupId>` undoes a run.

import { agentName } from "./agentInventory";
import type { RunResult } from "./types";

export type ShareKind = "skill" | "mcp";
export type ShareActionKind = "link" | "copy" | "add" | "replace" | "skip";

export interface ShareAction {
  kind: ShareKind;
  name: string;
  from: string;
  action: ShareActionKind;
  target: string;
  /** Writes a secret value into `target`. */
  secret: boolean;
  notes: string[];
  skipReason: string | null;
  /** For a skipped `file-has-comments`: the block to paste by hand, secrets as `${NAME}`. */
  snippet: string | null;
}

export interface SharePlan {
  schemaVersion: number;
  to: string;
  dryRun: boolean;
  backupId: string | null;
  /** Names written, in order (empty for a dry run). */
  done: string[];
  actions: ShareAction[];
  failed: { name: string; message: string } | null;
}

/** What one preview asks for: an agent, one kind, and either named items or everything it lacks. */
export interface ShareRequest {
  to: string;
  kind: ShareKind;
  from?: string | null;
  /** Empty: everything `to` lacks. */
  names: string[];
  /** Also list different copies (the column menu's second item, or a "Replace" button). */
  replace: boolean;
}

/** The command's stdout as parsed JSON; throws on anything but the contract's envelope. */
export function parseSharePlan(value: unknown): SharePlan {
  const v = (value ?? {}) as Record<string, unknown>;
  if (v.schemaVersion !== 1 || typeof v.to !== "string" || !Array.isArray(v.actions)) {
    throw new Error("haryx ai profile agents share did not print a share plan (is haryx older than the app?)");
  }
  return {
    schemaVersion: 1,
    to: v.to,
    dryRun: v.dryRun === true,
    backupId: typeof v.backupId === "string" ? v.backupId : null,
    done: Array.isArray(v.done) ? v.done.filter((n): n is string => typeof n === "string") : [],
    actions: (v.actions as ShareAction[]).map((a) => ({ ...a, notes: a.notes ?? [], snippet: a.snippet ?? null, skipReason: a.skipReason ?? null })),
    failed: (v.failed ?? null) as SharePlan["failed"],
  };
}

function baseArgs(r: ShareRequest, names: string[], replace: boolean): string[] {
  return [
    "ai", "profile", "agents", "share", "--to", r.to, "--kind", r.kind,
    ...(r.from ? ["--from", r.from] : []),
    ...names.flatMap((n) => ["--name", n]),
    ...(replace ? ["--replace"] : []),
  ];
}

export const previewArgs = (r: ShareRequest): string[] => [...baseArgs(r, r.names, r.replace), "--dry-run", "--json"];

/** Applies exactly the ticked actions; `--replace` only when a ticked one is a replacement. */
export function applyArgs(r: ShareRequest, ticked: ShareAction[]): string[] {
  const names = ticked.map((a) => a.name);
  return [...baseArgs(r, names, ticked.some((a) => a.action === "replace")), "--yes", "--json"];
}

export const rollbackArgs = (backupId: string): string[] => ["ai", "profile", "rollback", backupId];

/**
 * Whether a line starts ticked: writes into an empty place do; replacements wait for the user,
 * unless the user asked for that very replacement by name ("Replace Codex's copy"); skips have no tick.
 */
export function defaultTicked(a: ShareAction, r: ShareRequest): boolean {
  if (a.action === "skip") return false;
  if (a.action === "replace") return r.names.includes(a.name);
  return true;
}

/** The folder a skill lands in, or the file an MCP server is written to. */
function place(a: ShareAction): string {
  if (a.kind === "mcp") return a.target;
  const cut = a.target.replace(/[\\/]+$/, "").search(/[\\/][^\\/]*$/);
  return cut > 0 ? a.target.slice(0, cut) : a.target;
}

export function actionWords(a: ShareAction): string {
  switch (a.action) {
    case "link": return `Link into ${place(a)}`;
    case "copy": return `Copy into ${place(a)}`;
    case "add": return `Add to ${place(a)}`;
    case "replace": return `Replace the copy in ${place(a)}`;
    case "skip": return skipWords(a);
  }
}

export function skipWords(a: ShareAction): string {
  switch (a.skipReason) {
    case "from-plugin": return "Skipped: comes from a plugin, which changes with the plugin's version";
    case "builtin": return "Skipped: built into the agent it comes from";
    case "unsupported-transport": return "Skipped: the target cannot use this server's transport";
    case "file-has-comments": return `Skipped: ${a.target} has comments HaryX would lose. Paste this block by hand:`;
    case "exists": return "Skipped: already there";
    case "source-broken": return "Skipped: the copy it would come from is broken";
    default: return a.skipReason ? `Skipped: ${a.skipReason}` : "Skipped";
  }
}

export const secretWords = (a: ShareAction): string => `Holds a secret: written to ${a.target}`;

/** The CLI's notes, less the one that repeats the secret warning already shown. */
export function actionNotes(a: ShareAction): string[] {
  const secret = secretWords(a).toLowerCase();
  return a.notes.filter((n) => !(a.secret && n.toLowerCase() === secret));
}

/** How many items an apply wrote: every non-skipped line but the one that failed. */
/** How many items the apply wrote: the CLI lists them, so a run that stopped partway counts right. */
export function sharedCount(plan: SharePlan): number {
  return plan.done.length;
}

/** The inline notice after an apply. */
export function sharedNotice(plan: SharePlan): string {
  const n = sharedCount(plan);
  const shared = `Shared ${n} item${n === 1 ? "" : "s"} with ${agentName(plan.to)}`;
  if (!plan.failed) return `${shared}.`;
  return `${shared}. ${plan.failed.name} failed: ${plan.failed.message}. The items before it were kept.`;
}

/**
 * An apply's result. It is read from stdout whatever the exit code, since a run that fails partway
 * still prints the plan with `failed` and the backup to undo; anything else is the CLI's error.
 */
export function parseShareRun(r: RunResult): SharePlan {
  try {
    return parseSharePlan(JSON.parse(r.stdout));
  } catch (e) {
    throw new Error(r.ok ? (e as Error).message : r.message || "haryx ai profile agents share failed");
  }
}
