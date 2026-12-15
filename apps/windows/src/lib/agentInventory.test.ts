import { describe, expect, it } from "vitest";
import fixture from "../../../../packages/contracts/haryx/agent-inventory.json";
import {
  agentName,
  cellState,
  compareState,
  compareSummary,
  hasGap,
  inventoryArgs,
  isDifferentCopy,
  parseAgentInventory,
  rowsOf,
  stepRow,
  newestAgent,
  matchesQuery,
  shareChoice,
  viaWords,
} from "./agentInventory";

const inv = parseAgentInventory(fixture);

it("reads the CLI install command", () => {
  expect(inv.items.find((item) => item.name === "archify")?.install).toBe("npx skills add tt-a1i/archify --skill archify -g -y");
});
const ids = inv.agents.map((a) => a.id);
const item = (name: string) => inv.items.find((i) => i.name === name)!;

describe("agent inventory", () => {
  it("decodes the contract fixture", () => {
    expect(ids).toEqual(["claude-code", "codex", "antigravity"]);
    expect(inv.agents[2]?.error).toMatch(/mcp_config\.json/);
    expect(inv.notInstalled).toContain("cursor");
    expect(item("github").agents[0]?.mcp?.envKeys).toEqual(["GITHUB_TOKEN"]);
    expect(item("review").shadowed).toEqual([{ agent: "codex", source: "~/.agents/skills/review" }]);
    expect(inv.against?.covers).toEqual(["claude-code", "codex"]);
    expect(inv.against?.items.find((c) => c.name === "github")?.agent).toBe("codex");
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

  it("looks up the compared profile's state by kind, name and agent", () => {
    expect(compareState(inv.against, "skill", "review", "claude-code")).toBe("differs");
    expect(compareState(inv.against, "mcp", "github", "codex")).toBe("same");
    expect(compareState(inv.against, "mcp", "github", "claude-code")).toBeNull();
    expect(compareState(inv.against, "mcp", "review", "claude-code")).toBeNull();
    expect(compareState(null, "skill", "review", "claude-code")).toBeNull();
  });

  it("reads an older comparison without agents as Claude Code's", () => {
    const old = parseAgentInventory({ ...fixture, against: { profile: "w", covers: ["claude-code"], items: [{ kind: "skill", name: "x", state: "same" }] } });
    expect(compareState(old.against, "skill", "x", "claude-code")).toBe("same");
  });

  it("sums up a row's comparison across agents", () => {
    expect(compareSummary(inv.against, "skill", "archify")).toEqual({ text: "Same", warn: false });
    expect(compareSummary(inv.against, "skill", "review")).toEqual({ text: "Differs: Claude Code", warn: true });
    expect(compareSummary(inv.against, "skill", "deploy")).toEqual({ text: "Only in profile: Claude Code, Codex", warn: true });
    expect(compareSummary(inv.against, "mcp", "local-db")).toEqual({ text: "Only here: Claude Code", warn: false });
    expect(compareSummary(inv.against, "mcp", "linear")).toBeNull();
    expect(compareSummary(null, "skill", "review")).toBeNull();
    const mixed = {
      profile: "w",
      covers: ["claude-code", "codex", "cursor"],
      items: [
        { kind: "skill" as const, name: "x", agent: "cursor", state: "only-there" as const },
        { kind: "skill" as const, name: "x", agent: "codex", state: "differs" as const },
        { kind: "skill" as const, name: "x", agent: "claude-code", state: "same" as const },
      ],
    };
    expect(compareSummary(mixed, "skill", "x")?.text).toBe("Differs: Codex · Only in profile: Cursor");
  });

  it("adds rows only in the compared profile once, with no agent cells", () => {
    const skills = rowsOf(inv, "skill").map((r) => r.name);
    expect(skills).toEqual(["archify", "review", "skill-creator", "deploy"]);
    expect(rowsOf(inv, "skill").at(-1)?.agents).toEqual([]);
    expect(rowsOf({ ...inv, against: null }, "skill").map((r) => r.name)).not.toContain("deploy");
  });

  it("offers Add to an agent that lacks a row and Replace for a different copy", () => {
    expect(shareChoice(item("archify"), "antigravity")).toBe("add");
    expect(shareChoice(item("archify"), "codex")).toBeNull();
    expect(shareChoice(item("review"), "codex")).toBe("replace");
    expect(shareChoice(item("review"), "claude-code")).toBeNull();
    expect(shareChoice(item("linear"), "claude-code")).toBe("add");
    expect(shareChoice(item("swarm"), "codex")).toBeNull(); // plugins are never shared
    expect(shareChoice({ kind: "skill", agents: [] }, "codex")).toBeNull(); // only in the profile
  });

  it("names agents and sources in words", () => {
    expect(agentName("copilot")).toBe("GitHub Copilot");
    expect(agentName("vim")).toBe("vim");
    expect(viaWords("builtin")).toBe("Built-in");
    expect(viaWords("plugin:superpowers")).toBe("From plugin superpowers");
  });

  it("steps the selection with the arrow keys, held at the ends", () => {
    const keys = ["skill:a", "skill:b", "skill:c"];
    expect(stepRow(keys, null, 1)).toBe("skill:a");
    expect(stepRow(keys, "skill:gone", -1)).toBe("skill:a");
    expect(stepRow(keys, "skill:a", 1)).toBe("skill:b");
    expect(stepRow(keys, "skill:a", -1)).toBe("skill:a");
    expect(stepRow(keys, "skill:c", 1)).toBe("skill:c");
    expect(stepRow([], null, 1)).toBeNull();
  });

  it("names the newest copy only when copies differ and dates tell them apart", () => {
    const inv = parseAgentInventory(fixture);
    const row = (name: string) => inv.items.find((i) => i.name === name)!;
    expect(newestAgent(row("review"))).toBe("codex");
    expect(newestAgent(row("archify"))).toBeNull();
    expect(newestAgent({ agents: [
      { agent: "a", source: "", via: "own", hash: "x", status: "ok", enabled: null, mcp: null },
      { agent: "b", source: "", via: "own", hash: "y", status: "ok", enabled: null, mcp: null },
    ] })).toBeNull();
  });

  it("searches without case or Vietnamese accents", () => {
    expect(matchesQuery("codegraph", "có")).toBe(true);
    expect(matchesQuery("codegraph", " CODE ")).toBe(true);
    expect(matchesQuery("drawio", "đraw")).toBe(true);
    expect(matchesQuery("drawio", "tét")).toBe(false);
  });
});
