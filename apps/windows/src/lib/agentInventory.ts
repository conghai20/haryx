// `haryx ai profile agents --json [--against NAME]`: what every coding agent on this PC can use
// (packages/contracts/haryx/agent-inventory.json), and the rules the This machine table reads it by.

export type ItemKind = "skill" | "mcp" | "plugin";
export type CompareState = "same" | "differs" | "only-here" | "only-there";

export interface InventoryAgent {
  id: string;
  name: string;
  home: string;
  /** Files of this agent that could not be read; its other items are still listed. */
  error: string | null;
}

export interface McpInfo {
  transport: string;
  command: string | null;
  host: string | null;
  /** Names only, never values. */
  envKeys: string[];
}

export interface InventoryEntry {
  agent: string;
  source: string;
  /** "own" | "shared" | "builtin" | "plugin:<id>" */
  via: string;
  hash: string | null;
  /** "ok" | "broken" | "secret" | "needs-secret" | "unknown" */
  status: string;
  enabled: boolean | null;
  mcp: McpInfo | null;
  /** A skill folder's size; absent for MCP servers, plugins and older CLIs. */
  bytes?: number | null;
  /** When the skill folder's newest file changed (ISO 8601); absent like `bytes`. */
  modified?: string | null;
}

export interface InventoryItem {
  kind: ItemKind;
  name: string;
  origin: string | null;
  install?: string;
  sourceHint?: string;
  agents: InventoryEntry[];
  shadowed: { agent: string; source: string }[];
}

/** One line of a comparison: one (kind, name, agent). */
export interface CompareItem {
  kind: ItemKind;
  name: string;
  agent: string;
  state: CompareState;
}

export interface Against {
  profile: string;
  covers: string[];
  items: CompareItem[];
}

export interface AgentInventory {
  schemaVersion: number;
  agents: InventoryAgent[];
  notInstalled: string[];
  items: InventoryItem[];
  against: Against | null;
}

export const KINDS: { kind: ItemKind; title: string }[] = [
  { kind: "skill", title: "Skills" },
  { kind: "mcp", title: "MCP servers" },
  { kind: "plugin", title: "Plugins" },
];

/** Known agents' names, for `notInstalled` (which carries ids only). */
const AGENT_NAMES: Record<string, string> = {
  "claude-code": "Claude Code",
  codex: "Codex",
  "gemini-cli": "Gemini CLI",
  antigravity: "Antigravity",
  opencode: "OpenCode",
  copilot: "GitHub Copilot",
  cursor: "Cursor",
  windsurf: "Windsurf",
};

export const agentName = (id: string): string => AGENT_NAMES[id] ?? id;

export function inventoryArgs(against: string | null): string[] {
  return ["ai", "profile", "agents", "--json", ...(against ? ["--against", against] : [])];
}

/** The command's stdout as parsed JSON; throws on anything but the contract's envelope. */
export function parseAgentInventory(value: unknown): AgentInventory {
  const v = (value ?? {}) as Record<string, unknown>;
  if (v.schemaVersion !== 1 || !Array.isArray(v.agents) || !Array.isArray(v.items)) {
    throw new Error("haryx ai profile agents --json did not print an agent inventory (is haryx older than the app?)");
  }
  return {
    schemaVersion: 1,
    agents: v.agents as InventoryAgent[],
    notInstalled: Array.isArray(v.notInstalled) ? (v.notInstalled as string[]) : [],
    items: v.items as InventoryItem[],
    against: parseAgainst(v.against),
  };
}

/** A haryx from before per-agent comparisons sent no `agent`: its lines were Claude Code's. */
function parseAgainst(value: unknown): Against | null {
  if (!value) return null;
  const a = value as Against;
  return { ...a, items: a.items.map((c) => ({ ...c, agent: c.agent ?? "claude-code" })) };
}

/** A row has a gap when some listed agent has no entry for it, or its entries' copies differ. */
export function hasGap(item: Pick<InventoryItem, "kind" | "agents">, agents: string[]): boolean {
  if (item.kind === "plugin") return false;
  return (
    agents.some((id) => !item.agents.some((e) => e.agent === id)) ||
    item.agents.some((e) => isDifferentCopy(item, e))
  );
}

/**
 * An entry is a different copy when its hash is known and is not the row's first known hash. An
 * unknown hash never differs. Same rule as the CLI (`Item::differs`) and the macOS app.
 */
export function isDifferentCopy(item: Pick<InventoryItem, "agents">, entry: InventoryEntry): boolean {
  const reference = item.agents.find((e) => e.hash !== null)?.hash ?? null;
  return entry.hash !== null && reference !== null && entry.hash !== reference;
}

export type CellState = "none" | "problem" | "off" | "differs" | "uses";

/** What one agent's cell shows, most urgent first (the CLI's table reads the same way). */
export function cellState(item: Pick<InventoryItem, "agents">, agent: string): { state: CellState; entry: InventoryEntry | null } {
  const entry = item.agents.find((e) => e.agent === agent) ?? null;
  if (!entry) return { state: "none", entry };
  if (entry.status !== "ok") return { state: "problem", entry };
  if (entry.enabled === false) return { state: "off", entry };
  return { state: isDifferentCopy(item, entry) ? "differs" : "uses", entry };
}

/** The compared profile's state for one agent's copy of a row, or null when not mentioned. */
export function compareState(against: Against | null, kind: ItemKind, name: string, agent: string): CompareState | null {
  return against?.items.find((c) => c.kind === kind && c.name === name && c.agent === agent)?.state ?? null;
}

/** The order a row's summary names its differences in. */
const SUMMARY_ORDER: CompareState[] = ["differs", "only-here", "only-there"];

/**
 * The compare column's words for a row: "Same" when every agent the comparison mentions is the
 * same, otherwise each difference with its agents ("Differs: Codex · Only in profile: Cursor").
 * `warn` marks a row that differs or is missing here. Null when the comparison does not mention it.
 */
export function compareSummary(against: Against | null, kind: ItemKind, name: string): { text: string; warn: boolean } | null {
  if (!against) return null;
  const lines = against.items.filter((c) => c.kind === kind && c.name === name);
  if (lines.length === 0) return null;
  const order = (agent: string) => {
    const i = against.covers.indexOf(agent);
    return i < 0 ? against.covers.length : i;
  };
  const parts = SUMMARY_ORDER.flatMap((state) => {
    const agents = lines.filter((c) => c.state === state).map((c) => c.agent).sort((a, b) => order(a) - order(b));
    return agents.length > 0 ? [`${COMPARE_WORDS[state]}: ${agents.map(agentName).join(", ")}`] : [];
  });
  if (parts.length === 0) return { text: COMPARE_WORDS.same, warn: false };
  return { text: parts.join(" · "), warn: lines.some((c) => c.state === "differs" || c.state === "only-there") };
}

/**
 * What the side panel offers an agent for a row: "add" when it lacks the item, "replace" when it
 * holds a different copy, null otherwise. Plugins are never shared, and a row only in the compared
 * profile has no copy on this PC to share from.
 */
export function shareChoice(item: Pick<InventoryItem, "kind" | "agents">, agent: string): "add" | "replace" | null {
  if (item.kind === "plugin" || item.agents.length === 0) return null;
  const entry = item.agents.find((e) => e.agent === agent);
  if (!entry) return "add";
  return isDifferentCopy(item, entry) ? "replace" : null;
}

export const COMPARE_WORDS: Record<CompareState, string> = {
  same: "Same",
  differs: "Differs",
  "only-here": "Only here",
  "only-there": "Only in profile",
};

export const STATUS_WORDS: Record<string, string> = {
  ok: "OK",
  broken: "Broken",
  secret: "Holds a secret",
  "needs-secret": "Needs a secret",
  unknown: "Unknown",
};

/**
 * The table's rows for one kind: this PC's items, then the compared profile's items no agent here
 * has, once each however many of the profile's agents hold them.
 */
export function rowsOf(inv: AgentInventory, kind: ItemKind): InventoryItem[] {
  const here = inv.items.filter((i) => i.kind === kind);
  const names = new Set(here.map((i) => i.name));
  const there = (inv.against?.items ?? [])
    .filter((c) => c.kind === kind && c.state === "only-there" && !names.has(c.name))
    .map((c) => c.name);
  const extra = [...new Set(there)].map((name): InventoryItem => ({ kind, name, origin: null, agents: [], shadowed: [] }));
  return [...here, ...extra];
}

/**
 * The copy to keep when a row's copies differ: the agent whose copy changed last. Null while every
 * copy is the same, or when the newest cannot be told apart (no dates, or a tie). Same rule as macOS.
 */
export function newestAgent(item: Pick<InventoryItem, "agents">): string | null {
  if (new Set(item.agents.map((e) => e.hash).filter((h) => h !== null)).size < 2) return null;
  const dated = item.agents.flatMap((e) => (e.modified ? [{ agent: e.agent, at: Date.parse(e.modified) }] : []))
    .filter((d) => !Number.isNaN(d.at));
  const latest = Math.max(...dated.map((d) => d.at));
  const top = dated.filter((d) => d.at === latest);
  return top.length === 1 ? top[0]!.agent : null;
}

/**
 * A search ignores case and accents, so a query typed with a Vietnamese keyboard ("có") still finds
 * "codegraph". Đ has no decomposition, so it is mapped to d first. Same rule as macOS.
 */
export function matchesQuery(name: string, query: string): boolean {
  const fold = (s: string) => s.replace(/[đĐ]/g, "d").normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  return fold(name).includes(fold(query.trim()));
}

/**
 * The row an arrow key lands on: one step from `current` (`step` is 1 for down, -1 for up), held at
 * the ends. With no row selected, or the selected one filtered away, it starts at the first row.
 */
export function stepRow(keys: string[], current: string | null, step: 1 | -1): string | null {
  if (keys.length === 0) return null;
  const at = current === null ? -1 : keys.indexOf(current);
  if (at === -1) return keys[0] ?? null;
  return keys[Math.min(Math.max(at + step, 0), keys.length - 1)] ?? null;
}

/** Where an entry comes from, in words. */
export function viaWords(via: string): string {
  if (via === "own") return "Own";
  if (via === "shared") return "Shared";
  if (via === "builtin") return "Built-in";
  if (via.startsWith("plugin:")) return `From plugin ${via.slice("plugin:".length)}`;
  return via;
}
