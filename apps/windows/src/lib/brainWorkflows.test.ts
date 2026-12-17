import { describe, expect, it } from "vitest";
import fixture from "../../../../packages/contracts/haryx/brain-workflows.json";
import { agentsTitle, diffLineKind, elapsedText, STATE_LABEL, linkedText, parseGenerated, providerNotice, validDescription, validName, parseWorkflowDiff, parseWorkflowList, reviewTitle, workflowNote } from "./brainWorkflows";

describe("brain workflows contract", () => {
  const list = parseWorkflowList(fixture);

  it("reads every workflow with its state", () => {
    expect(list.workflows.map((w) => [w.name, w.state])).toEqual([
      ["podcast-actions", "changed"],
      ["reading-synthesis", "applied"],
      ["weekly", "invalid"],
      ["meeting-notes", "not-applied"],
    ]);
    expect(list.workflows[2]?.problem).toContain("run.sh");
    expect(list.workflows[1]?.agentsLinked).toHaveLength(3);
    expect(list.workflows[3]?.sha256).toHaveLength(64);
  });

  it("reads the presets and whether each was added", () => {
    expect(list.presets).toEqual([expect.objectContaining({ name: "reading-synthesis", added: true })]);
  });

  it("reads which providers are ready", () => {
    expect(list.providers.map((p) => [p.id, p.ready])).toEqual([["claude", true], ["codex", false], ["zed", false]]);
    expect(list.providers[1]?.reason).toContain("Codex");
  });

  it("reads a generate reply, and checks names and descriptions", () => {
    const reply = parseGenerated({ ok: true, name: "x", path: "p", workflow: fixture.workflows[3] });
    expect(reply?.workflow.state).toBe("not-applied");
    expect(reply?.workflow.sha256).toHaveLength(64);
    expect(parseGenerated({ ok: true })).toBeNull();
    expect(["weekly", "a1-b", "-x", "Weekly", "", "a".repeat(65)].map(validName)).toEqual([true, true, false, false, false, false]);
    expect([validDescription("  "), validDescription("do it"), validDescription("a".repeat(4001))]).toEqual([false, true, false]);
    expect(providerNotice("Codex")).toBe("Codex reads your vault to learn how it is organised. Your notes are sent to Codex.");
  });

  it("survives a document that is not the contract", () => {
    expect(parseWorkflowList(null)).toEqual({ workflows: [], presets: [], providers: [] });
    expect(parseWorkflowList({ workflows: [{ state: "applied" }, { name: "x", state: "weird" }] }).workflows).toEqual([
      expect.objectContaining({ name: "x", state: "invalid" }),
    ]);
    expect(parseWorkflowDiff({ ok: true, diff: "+a" })).toBe("+a");
    expect(parseWorkflowDiff({})).toBe("");
  });

  it("words the dialog, the count and the note path", () => {
    expect(reviewTitle("changed")).toBe("Changes since it was applied on this PC");
    expect(reviewTitle("not-applied")).toBe("Your AI agents on this PC will follow these steps");
    expect(linkedText(list.workflows[1]!)).toBe("3 agents linked · 1 skipped");
    expect(linkedText(list.workflows[0]!)).toBe("1 agent linked");
    expect(linkedText(list.workflows[2]!)).toBe("No agents linked");
    expect(linkedText({ ...list.workflows[2]!, agentsLinked: ["claude"], agentsSkipped: [{ agent: "zed", reason: "no skills" }] })).toBe("1 agent linked · 1 skipped");
    expect(agentsTitle({ ...list.workflows[2]!, agentsLinked: ["claude", "codex"], agentsSkipped: [{ agent: "zed", reason: "no skills" }] })).toBe("claude, codex\nSkipped: zed (no skills)");
    expect(STATE_LABEL.invalid).toBe("Can't apply");
    expect(["+a", "-b", " c", "…"].map(diffLineKind)).toEqual(["add", "del", "ctx", "ctx"]);
    expect([elapsedText(5), elapsedText(125)]).toEqual(["0:05", "2:05"]);
    expect(workflowNote("weekly")).toBe("_workflows/weekly/SKILL.md");
  });
});
