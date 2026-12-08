import { describe, expect, it } from "vitest";
import { foldLog, logSummary } from "./autoLog";
import type { AutoEvent } from "./types";

const ev = (kind: string, min: number, over: Partial<AutoEvent> = {}): AutoEvent => ({
  kind,
  ts: new Date(Date.UTC(2026, 11, 8, 21, min)).toISOString(),
  summary: kind,
  severity: "info",
  notificationTitle: null,
  routine: kind === "poll",
  ...over,
});

describe("auto-switch log", () => {
  it("folds a run of routine checks into one line with its reading", () => {
    const stayed = (m: number) => ev("no-switch", m, { routine: true, summary: "Stayed", reading: "week 38%, switches at 50%" });
    const lines = foldLog([ev("poll", 0), stayed(0), ev("poll", 1), stayed(1), ev("poll", 2), stayed(2), ev("switch", 3, { severity: "notable" })]);
    expect(lines).toHaveLength(2);
    expect(lines[0]!.count).toBe(3);
    expect(logSummary(lines[0]!, () => "21:00")).toBe("Checked 3 times since 21:00, no switch needed (week 38%, switches at 50%)");
    expect(lines[1]!.event.kind).toBe("switch");
  });

  it("keeps a lone event as it is", () => {
    const lines = foldLog([ev("error", 0, { routine: false, summary: "Error: boom" })]);
    expect(logSummary(lines[0]!, () => "")).toBe("Error: boom");
  });
});
