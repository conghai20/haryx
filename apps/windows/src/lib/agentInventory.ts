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
}

export interface InventoryItem {
  kind: ItemKind;
  name: string;
  origin: string | null;
  agents: InventoryEntry[];
  shadowed: { agent: string; source: string }[];
}

export interface CompareItem {
  kind: ItemKind;
  name: string;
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
    against: (v.against ?? null) as Against | null,
  };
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

/** The compared profile's state for a row, or null when the comparison does not mention it. */
export function compareState(against: Against | null, kind: ItemKind, name: string): CompareState | null {
  return against?.items.find((c) => c.kind === kind && c.name === name)?.state ?? null;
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

/** The table's rows for one kind: this PC's items, then the compared profile's items missing here. */
export function rowsOf(inv: AgentInventory, kind: ItemKind): InventoryItem[] {
  const here = inv.items.filter((i) => i.kind === kind);
  const there = (inv.against?.items ?? [])
    .filter((c) => c.kind === kind && c.state === "only-there" && !here.some((i) => i.name === c.name))
    .map((c): InventoryItem => ({ kind, name: c.name, origin: null, agents: [], shadowed: [] }));
  return [...here, ...there];
}

/** Where an entry comes from, in words. */
export function viaWords(via: string): string {
  if (via === "own") return "Own";
  if (via === "shared") return "Shared";
  if (via === "builtin") return "Built-in";
  if (via.startsWith("plugin:")) return `From plugin ${via.slice("plugin:".length)}`;
  return via;
}
