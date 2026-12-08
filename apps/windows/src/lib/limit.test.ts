import { describe, expect, it } from "vitest";
import type { FeedAccount, FeedWindow } from "./feed";
import { atLimitUntil, claudeLimitNote, feedAtLimit, feedLimitNote, isStale, readingCue, runOutRow } from "./limit";
import type { Account } from "./types";

const now = new Date(2026, 11, 8, 18, 0).getTime();
const at = (h: number, m = 0, dayOffset = 0) => new Date(2026, 11, 8 + dayOffset, h, m).toISOString();

const win = (over: Partial<FeedWindow> = {}): FeedWindow => ({
  kind: "fiveHour", label: "5-hour", pct: 40, resetsAt: null, expectedPct: null, projectedExhaustionAt: null,
  willLastToReset: null, readAt: null, stale: false, group: null, ...over,
});

const feedAccount = (windows: FeedWindow[]): FeedAccount => ({
  id: "codex:1", provider: "codex", num: 1, alias: "home", email: null, label: "home", plan: null, credential: "chatgpt",
  keyHint: null, active: false, signedIn: true, disabled: false, usageError: null, windows, extras: null,
});

describe("reading cue", () => {
  it("names the tier in words, so it reads without colour", () => {
    expect(readingCue(null, true)).toBeNull();
    expect(readingCue(40, false)).toBeNull();
    expect(readingCue(40, true)).toBe("ahead of pace");
    expect(readingCue(85, false)).toBe("near limit");
    expect(readingCue(100, false)).toBe("at limit");
    expect(readingCue(101, true)).toBe("at limit");
  });
});

describe("at limit until", () => {
  it("gives the reset clock, with the weekday when it is not today", () => {
    expect(atLimitUntil(null, now)).toBe("At limit");
    expect(atLimitUntil(at(17), now)).toBe("At limit");
    expect(atLimitUntil(at(21), now)).toMatch(/^At limit until \d/);
    expect(atLimitUntil(at(9, 0, 1), now)).toMatch(/^At limit until [A-Za-z]+\.? \d/);
  });

  it("reads a Claude account's latest window at its limit", () => {
    const a = { usage: { fiveHour: { pct: 101, resetsAt: at(21) }, sevenDay: { pct: 40, resetsAt: at(9, 0, 3) } } } as unknown as Account;
    expect(claudeLimitNote(a, now)).toMatch(/^At limit until \d/);
    const ok = { usage: { fiveHour: { pct: 50 }, sevenDay: { pct: 40 } } } as unknown as Account;
    expect(claudeLimitNote(ok, now)).toBeNull();
  });

  it("reads another provider's windows", () => {
    expect(feedAtLimit(feedAccount([win()]))).toBe(false);
    const full = feedAccount([win(), win({ kind: "sevenDay", label: "Week", pct: 100, resetsAt: at(21) })]);
    expect(feedAtLimit(full)).toBe(true);
    expect(feedLimitNote(full, now)).toMatch(/^At limit until/);
    expect(feedLimitNote(feedAccount([win()]), now)).toBeNull();
  });
});

describe("past and stale readings", () => {
  it("says a run-out time that has passed as a fact", () => {
    expect(runOutRow(at(17), "17:00", now)).toEqual({ label: "5-hour", value: "Ran out at 17:00", past: true });
    expect(runOutRow(at(21), "21:00", now)).toEqual({ label: "5-hour run-out", value: "21:00", past: false });
  });

  it("calls a reading stale past three refreshes", () => {
    expect(isStale(170, 60)).toBe(false);
    expect(isStale(181, 60)).toBe(true);
    expect(isStale(null, 60)).toBe(false);
  });
});
