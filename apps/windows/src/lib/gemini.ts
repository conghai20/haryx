// Gemini CLI accounts (`haryx ai --provider gemini …`): the JSON the CLI prints
// (contract: packages/contracts/haryx/gemini-list.json) and the words the panes show for it.
// Pure, so the tests read it without Tauri; the state lives in gemini.svelte.ts.

import type { UsageReport } from "./usage";

/** The AI section's provider picker. Claude is the default; the tray and flyout stay Claude-only. */
/**
 * Claude; Google (sign-ins run in Antigravity CLI, API keys and Vertex projects in Gemini CLI); or
 * Codex (ChatGPT sign-ins and OpenAI API keys in Codex CLI).
 */
export type Provider = "claude" | "google" | "codex";

/** Every Gemini command starts with these words. */
export const GEMINI = ["ai", "--provider", "gemini"] as const;

export interface GeminiAccount {
  num: number;
  alias: string | null;
  provider: "gemini";
  /** `api_key`, or `vertex` (a Google Cloud project, optionally with an express-mode key). */
  credential: "api_key" | "vertex";
  /** The key's last four characters; null when no key is stored (Vertex on Application Default Credentials). */
  keyHint: string | null;
  vertex: { project: string; location: string } | null;
  active: boolean;
}

export interface GeminiList {
  schemaVersion: number;
  provider: "gemini";
  /** The number a plain `gemini` uses; null when none was switched to. */
  active: number | null;
  accounts: GeminiAccount[];
}

/** `add-key`, `add-vertex`, `switch`, `alias` and `remove` print this on success. */
export interface GeminiResult {
  ok: true;
  account: GeminiAccount;
  /** Why the switch may not take, e.g. a project `.env` or a shell `GEMINI_API_KEY` that wins. */
  warnings: string[];
}

/** `ai --provider gemini doctor --json`. */
export interface GeminiDoctor {
  provider: "gemini";
  installed: boolean;
  path: string | null;
  version: string | null;
  supported: boolean;
  minVersion: string;
  install: string;
  accounts: number;
}

/** `ai --provider gemini usage --json`: the shared usage report plus its provider. */
export type GeminiUsage = UsageReport & { provider: "gemini" };

/** `list --json`'s stdout as parsed JSON; throws on anything but the contract's envelope. */
export function parseGeminiList(value: unknown): GeminiList {
  const v = (value ?? {}) as Record<string, unknown>;
  if (!Array.isArray(v.accounts)) throw new Error("haryx ai --provider gemini list --json did not print an account list");
  const accounts = v.accounts.map((row: unknown) => {
    const r = (row ?? {}) as Record<string, unknown>;
    if (typeof r.num !== "number") throw new Error("haryx printed a Gemini account without a number");
    const vertex = r.vertex as GeminiAccount["vertex"];
    return {
      num: r.num,
      alias: typeof r.alias === "string" ? r.alias : null,
      provider: "gemini" as const,
      credential: r.credential === "vertex" ? ("vertex" as const) : ("api_key" as const),
      keyHint: typeof r.keyHint === "string" ? r.keyHint : null,
      vertex: vertex && typeof vertex.project === "string" ? { project: vertex.project, location: vertex.location ?? "" } : null,
      active: r.active === true,
    };
  });
  return {
    schemaVersion: typeof v.schemaVersion === "number" ? v.schemaVersion : 1,
    provider: "gemini",
    active: typeof v.active === "number" ? v.active : null,
    accounts,
  };
}

/** The row's title: its alias, else "Account N". */
export function geminiName(a: Pick<GeminiAccount, "num" | "alias">): string {
  return a.alias ?? `Account ${a.num}`;
}

/** "API key …1234", or "Vertex my-proj (us-central1)" plus ", key …abcd" when an express key is stored. */
export function geminiKind(a: GeminiAccount): string {
  if (a.credential === "vertex" && a.vertex) {
    const base = `Vertex ${a.vertex.project} (${a.vertex.location})`;
    return a.keyHint ? `${base}, key …${a.keyHint}` : base;
  }
  return a.keyHint ? `API key …${a.keyHint}` : "API key";
}

/** The doctor's verdict as a banner line (macOS words), or null when the CLI (`name`) is ready. */
export function doctorProblem(
  d: Pick<GeminiDoctor, "installed" | "supported" | "version" | "minVersion">,
  name = "Gemini CLI",
): string | null {
  if (!d.installed) return `${name} is not installed.`;
  if (!d.supported) {
    return `${name} ${d.version ? `${d.version} ` : ""}is older than ${d.minVersion}, the oldest HaryX supports.`;
  }
  return null;
}

/** A usage row's account key as the Usage pane names it: "N. alias", else "Account N". */
export function usageAccountLabel(key: string, accounts: readonly GeminiAccount[]): string {
  const a = accounts.find((x) => String(x.num) === key);
  return a?.alias ? `${a.num}. ${a.alias}` : `Account ${key}`;
}

/** `add-key` with the key on stdin, never in argv. */
export function addKeyArgs(alias: string): string[] {
  const name = alias.trim();
  return [...GEMINI, "add-key", "-", ...(name ? ["--alias", name] : []), "--json"];
}

/** `add-vertex`; `--key -` only when an express key is given (it goes on stdin). */
export function addVertexArgs(project: string, location: string, hasKey: boolean, alias: string): string[] {
  const name = alias.trim();
  return [
    ...GEMINI,
    "add-vertex",
    "--project",
    project.trim(),
    "--location",
    location.trim(),
    ...(hasKey ? ["--key", "-"] : []),
    ...(name ? ["--alias", name] : []),
    "--json",
  ];
}

/** `alias N NAME`, or `alias N --unset` for an empty name; `base` picks the provider. */
export function aliasArgs(num: number, alias: string, base: readonly string[] = GEMINI): string[] {
  const name = alias.trim();
  return [...base, "alias", String(num), ...(name ? [name] : ["--unset"]), "--json"];
}

/** Shared by the dashboard and the flyout, which follow each other through `storage` events. */
export const PROVIDER_KEY = "haryx.aiProvider";

/** The last provider picked on this PC; Claude when none was, or storage is unavailable. */
export function loadProvider(): Provider {
  try {
    const p = localStorage.getItem(PROVIDER_KEY);
    if (p === "codex") return "codex";
    // 0.3.11 had separate Gemini and Antigravity tabs; both are now Google.
    return p === "google" || p === "gemini" || p === "antigravity" ? "google" : "claude";
  } catch {
    return "claude";
  }
}

export function saveProvider(p: Provider): void {
  try {
    localStorage.setItem(PROVIDER_KEY, p);
  } catch {
    // A per-viewer convenience: without storage the picker starts on Claude next time.
  }
}
