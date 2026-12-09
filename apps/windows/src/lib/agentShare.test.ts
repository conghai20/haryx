import { describe, expect, it } from "vitest";
import fixture from "../../../../packages/contracts/haryx/agent-share-plan.json";
import {
  actionNotes,
  actionWords,
  applyArgs,
  defaultTicked,
  parseSharePlan,
  parseShareRun,
  previewArgs,
  rollbackArgs,
  sharedCount,
  sharedNotice,
  skipWords,
  type ShareRequest,
} from "./agentShare";

const plan = parseSharePlan(fixture);
const action = (name: string) => plan.actions.find((a) => a.name === name)!;
const all: ShareRequest = { to: "antigravity", kind: "skill", names: [], replace: false };

describe("agent share", () => {
  it("decodes the contract fixture", () => {
    expect(plan.to).toBe("antigravity");
    expect(plan.dryRun).toBe(true);
    expect(plan.backupId).toBeNull();
    expect(plan.failed).toBeNull();
    expect(plan.actions.map((a) => a.action)).toEqual(["link", "replace", "skip", "add", "skip"]);
    expect(action("github").secret).toBe(true);
    expect(action("docs").snippet).toMatch(/\$\{Authorization\}/);
  });

  it("rejects output that is not a share plan", () => {
    expect(() => parseSharePlan({ items: [] })).toThrow(/share plan/);
    expect(() => parseSharePlan(null)).toThrow();
  });

  it("builds the preview: --to, --kind, then the names, --from and --replace when asked", () => {
    expect(previewArgs(all)).toEqual(["ai", "profile", "agents", "share", "--to", "antigravity", "--kind", "skill", "--dry-run", "--json"]);
    expect(previewArgs({ to: "codex", kind: "mcp", from: "claude-code", names: ["github"], replace: true })).toEqual([
      "ai", "profile", "agents", "share", "--to", "codex", "--kind", "mcp", "--from", "claude-code",
      "--name", "github", "--replace", "--dry-run", "--json",
    ]);
  });

  it("applies only the ticked names, with --replace only for a ticked replacement", () => {
    expect(applyArgs(all, [action("archify")])).toEqual([
      "ai", "profile", "agents", "share", "--to", "antigravity", "--kind", "skill", "--name", "archify", "--yes", "--json",
    ]);
    expect(applyArgs({ ...all, replace: true }, [action("archify"), action("review")])).toEqual([
      "ai", "profile", "agents", "share", "--to", "antigravity", "--kind", "skill",
      "--name", "archify", "--name", "review", "--replace", "--yes", "--json",
    ]);
    expect(applyArgs({ ...all, replace: true }, [action("archify")])).not.toContain("--replace");
    expect(rollbackArgs("20261209-1")).toEqual(["ai", "profile", "rollback", "20261209-1"]);
  });

  it("ticks writes into empty places, not replacements or skips", () => {
    expect(defaultTicked(action("archify"), all)).toBe(true);
    expect(defaultTicked(action("github"), all)).toBe(true);
    expect(defaultTicked(action("review"), all)).toBe(false);
    expect(defaultTicked(action("mem-search"), all)).toBe(false);
    // "Replace Codex's copy" asked for this very replacement.
    expect(defaultTicked(action("review"), { ...all, names: ["review"], replace: true })).toBe(true);
  });

  it("says each action in words", () => {
    expect(actionWords(action("archify"))).toBe("Link into ~/.gemini/config/skills");
    expect(actionWords(action("github"))).toBe("Add to ~/.gemini/config/mcp_config.json");
    expect(actionWords(action("review"))).toBe("Replace the copy in ~/.gemini/config/skills");
    expect(actionWords(action("mem-search"))).toMatch(/comes from a plugin/);
    expect(skipWords(action("docs"))).toMatch(/~\/\.copilot\/mcp-config\.json has comments/);
    expect(skipWords({ ...action("docs"), skipReason: "something-new" })).toBe("Skipped: something-new");
  });

  it("drops the note that repeats the secret warning", () => {
    expect(actionNotes(action("github"))).toEqual([]);
    expect(actionNotes(action("review"))).toEqual(["the copy there moves into the backup"]);
  });

  it("counts what an apply wrote and names a failure", () => {
    // The count comes from the names the CLI wrote, not from the plan's lines.
    const done = { ...plan, dryRun: false, backupId: "b1", done: ["archify", "review", "github"] };
    expect(sharedCount(done)).toBe(3);
    expect(sharedNotice(done)).toBe("Shared 3 items with Antigravity.");
    // It stopped at github: only what came before it was written.
    const failed = { ...done, done: ["archify", "review"], failed: { name: "github", message: "permission denied" } };
    expect(sharedCount(failed)).toBe(2);
    expect(sharedNotice(failed)).toBe("Shared 2 items with Antigravity. github failed: permission denied. The items before it were kept.");
  });

  it("reads an apply's plan from stdout whatever the exit code", () => {
    const out = JSON.stringify({ ...fixture, failed: { name: "github", message: "x" } });
    expect(parseShareRun({ ok: false, status: 1, stdout: out, message: "x" }).failed?.name).toBe("github");
    expect(() => parseShareRun({ ok: false, status: 2, stdout: "", message: "no such agent" })).toThrow("no such agent");
    expect(() => parseShareRun({ ok: true, status: 0, stdout: "{}", message: "" })).toThrow(/share plan/);
  });
});
