import { describe, expect, it } from "vitest";
import fixture from "../../../../packages/contracts/haryx/brain-workflows.json";
import { parseWorkflowList } from "./brainWorkflows";
import { lastRunLine, localTime, parseRunNote, repeatText, savedText, scheduleChanged, scheduleLine, scheduleWhen, validTime } from "./brainWorkflowRuns";

describe("workflow runs contract", () => {
  const list = parseWorkflowList(fixture);
  const [changed, applied, invalid] = list.workflows;

  it("reads each workflow's schedule, next run and last run", () => {
    expect(applied?.schedule).toEqual({ provider: "claude", repeat: "weekly", time: "08:00", weekday: "mon", hours: null, since: "2026-12-14T02:00:00Z" });
    expect(applied?.nextRun).toBe("2026-12-28T01:00:00Z");
    expect(applied?.lastRun).toEqual({ at: "2026-12-21T01:01:40Z", provider: "claude", scheduled: true, note: "inbox/2026-12-21 reading-synthesis.md", error: null });
    expect(changed?.schedule?.repeat).toBe("hours");
    expect(changed?.schedule?.hours).toBe(6);
    expect(changed?.lastRun?.error).toContain("not signed in");
    expect([invalid?.schedule, invalid?.nextRun, invalid?.lastRun]).toEqual([null, null, null]);
  });

  it("drops a schedule it cannot read", () => {
    const w = parseWorkflowList({ workflows: [{ name: "w", schedule: { provider: "claude", repeat: "monthly" }, lastRun: { note: "x" } }] }).workflows[0];
    expect([w?.schedule, w?.lastRun]).toEqual([null, null]);
  });

  it("reads the run reply's note", () => {
    expect(parseRunNote({ ok: true, name: "weekly", note: "inbox/2026-12-22 weekly.md" })).toBe("inbox/2026-12-22 weekly.md");
    expect(parseRunNote({})).toBeNull();
    expect(savedText("inbox/a.md")).toBe("Saved inbox/a.md");
  });
});

describe("workflow run words", () => {
  const weekly = { provider: "claude", repeat: "weekly" as const, time: "08:00", weekday: "mon" as const, hours: null, since: null };

  it("says how often it runs", () => {
    expect(repeatText(weekly)).toBe("every Monday at 08:00");
    expect(repeatText({ ...weekly, repeat: "daily", weekday: null })).toBe("every day at 08:00");
    expect(repeatText({ ...weekly, repeat: "hours", time: null, weekday: null, hours: 6 })).toBe("every 6 hours");
    expect(repeatText({ ...weekly, repeat: "hours", time: null, weekday: null, hours: 1 })).toBe("every hour");
  });

  it("gives the next run in local time, or due now when past", () => {
    const next = new Date(2026, 11, 28, 8, 0).toISOString();
    expect(localTime(next)).toBe("Mon 28 Dec 08:00");
    expect(localTime("nope")).toBeNull();
    const now = new Date(2026, 11, 22, 12, 0);
    expect(scheduleLine(weekly, "Claude Code", next, now)).toBe("Runs every Monday at 08:00 with Claude Code · next Mon 28 Dec 08:00");
    expect(scheduleLine(weekly, "Claude Code", new Date(2026, 11, 22, 11, 0).toISOString(), now)).toBe("Runs every Monday at 08:00 with Claude Code · next due now");
    expect(scheduleLine(weekly, "Claude Code", null, now)).toBe("Runs every Monday at 08:00 with Claude Code");
  });

  it("says what the last run saved or why it failed", () => {
    const at = new Date(2026, 11, 21, 8, 1).toISOString();
    expect(lastRunLine({ at, provider: "claude", scheduled: true, note: "inbox/a.md", error: null })).toBe("Last run Mon 21 Dec 08:01: saved inbox/a.md");
    expect(lastRunLine({ at, provider: "codex", scheduled: true, note: null, error: "not signed in" })).toBe("Last run Mon 21 Dec 08:01: failed: not signed in");
  });
});

describe("schedule control", () => {
  it("builds what it sends and refuses bad values", () => {
    expect(scheduleWhen("off", "", "", "mon", 0)).toBeNull();
    expect(scheduleWhen("daily", "claude", "08:00", "mon", 6)).toEqual({ repeat: "daily", provider: "claude", at: "08:00" });
    expect(scheduleWhen("weekly", "claude", "23:59", "fri", 6)).toEqual({ repeat: "weekly", provider: "claude", day: "fri", at: "23:59" });
    expect(scheduleWhen("hours", "codex", "", "mon", 24)).toEqual({ repeat: "hours", provider: "codex", hours: 24 });
    for (const bad of [scheduleWhen("hours", "codex", "", "mon", 0), scheduleWhen("hours", "codex", "", "mon", 25), scheduleWhen("hours", "codex", "", "mon", 1.5), scheduleWhen("daily", "claude", "24:00", "mon", 6), scheduleWhen("daily", "", "08:00", "mon", 6)]) {
      expect(bad).toBe("invalid");
    }
    expect([validTime("08:00"), validTime("8:00"), validTime("08:60")]).toEqual([true, false, false]);
  });

  it("knows when the choice differs from the saved schedule", () => {
    const saved = { provider: "claude", repeat: "weekly" as const, time: "08:00", weekday: "mon" as const, hours: null, since: null };
    expect(scheduleChanged(saved, { repeat: "weekly", provider: "claude", day: "mon", at: "08:00" })).toBe(false);
    expect(scheduleChanged(saved, { repeat: "weekly", provider: "claude", day: "tue", at: "08:00" })).toBe(true);
    expect(scheduleChanged(saved, { repeat: "daily", provider: "claude", at: "08:00" })).toBe(true);
    expect(scheduleChanged(saved, null)).toBe(true);
    expect(scheduleChanged(null, null)).toBe(false);
    expect(scheduleChanged(null, { repeat: "hours", provider: "claude", hours: 6 })).toBe(true);
  });
});
