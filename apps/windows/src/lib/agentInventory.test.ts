import { describe, expect, it } from "vitest";
import fixture from "../../../../packages/contracts/haryx/agent-inventory.json";
import {
  agentName,
  cellState,
  compareState,
  hasGap,
  inventoryArgs,
  isDifferentCopy,
  parseAgentInventory,
  rowsOf,
  viaWords,
} from "./agentInventory";

const inv = parseAgentInventory(fixture);
const ids = inv.agents.map((a) => a.id);
const item = (name: string) => inv.items.find((i) => i.name === name)!;

describe("agent inventory", () => {
  it("decodes the contract fixture", () => {
    expect(ids).toEqual(["claude-code", "codex", "antigravity"]);
    expect(inv.agents[2]?.error).toMatch(/mcp_config\.json/);
    expect(inv.notInstalled).toContain("cursor");
    expect(item("github").agents[0]?.mcp?.envKeys).toEqual(["GITHUB_TOKEN"]);
    expect(item("review").shadowed).toEqual([{ agent: "codex", source: "~/.agents/skills/review" }]);
    expect(inv.against?.covers).toEqual(["claude-code"]);
  });

  it("rejects output that is not the inventory", () => {
    expect(() => parseAgentInventory({ profiles: [] })).toThrow(/agent inventory/);
    expect(() => parseAgentInventory(null)).toThrow();
  });

  it("builds the command, with --against only when comparing", () => {
    expect(inventoryArgs(null)).toEqual(["ai", "profile", "agents", "--json"]);
    expect(inventoryArgs("work")).toEqual(["ai", "profile", "agents", "--json", "--against", "work"]);
  });

  it("keeps a row as a gap when an agent lacks it or the copies differ", () => {
    expect(hasGap(item("archify"), ["claude-code", "codex"])).toBe(false);
    expect(hasGap(item("archify"), ids)).toBe(true); // Antigravity has no entry
    expect(hasGap(item("review"), ["claude-code", "codex"])).toBe(true); // hashes differ
    expect(hasGap(item("claude-mem"), ["claude-code", "codex"])).toBe(false); // null hashes are equal
  });

  it("never counts a plugin as a gap, nor an unknown hash as different", () => {
    expect(hasGap(item("swarm"), ids)).toBe(false);
    const review = item("review");
    const unknown = { ...review, agents: [{ ...review.agents[0]!, hash: null }, review.agents[1]!] };
    expect(isDifferentCopy(unknown, unknown.agents[0]!)).toBe(false);
    expect(isDifferentCopy(unknown, unknown.agents[1]!)).toBe(false);
  });

  it("marks a different copy against the row's first entry", () => {
    const review = item("review");
    expect(isDifferentCopy(review, review.agents[0]!)).toBe(false);
    expect(isDifferentCopy(review, review.agents[1]!)).toBe(true);
  });

  it("reads each cell, problems and off before copies", () => {
    expect(cellState(item("archify"), "codex").state).toBe("uses");
    expect(cellState(item("archify"), "antigravity")).toEqual({ state: "none", entry: null });
    expect(cellState(item("review"), "codex").state).toBe("differs");
    expect(cellState(item("github"), "claude-code").state).toBe("problem");
    expect(cellState(item("local-db"), "claude-code").state).toBe("problem");
    expect(cellState(item("swarm"), "antigravity").state).toBe("off");
  });

  it("looks up the compared profile's state by kind and name", () => {
    expect(compareState(inv.against, "skill", "review")).toBe("differs");
    expect(compareState(inv.against, "mcp", "local-db")).toBe("only-here");
    expect(compareState(inv.against, "mcp", "review")).toBeNull();
    expect(compareState(null, "skill", "review")).toBeNull();
  });

  it("adds rows only in the compared profile, with no agent cells", () => {
    const skills = rowsOf(inv, "skill").map((r) => r.name);
    expect(skills).toEqual(["archify", "review", "skill-creator", "deploy"]);
    expect(rowsOf(inv, "skill").at(-1)?.agents).toEqual([]);
    expect(rowsOf({ ...inv, against: null }, "skill").map((r) => r.name)).not.toContain("deploy");
  });

  it("names agents and sources in words", () => {
    expect(agentName("copilot")).toBe("GitHub Copilot");
    expect(agentName("vim")).toBe("vim");
    expect(viaWords("builtin")).toBe("Built-in");
    expect(viaWords("plugin:superpowers")).toBe("From plugin superpowers");
  });
});
