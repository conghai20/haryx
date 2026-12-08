import { describe, expect, it } from "vitest";
import type { FeedAccount, FeedWindow } from "./feed";
import { API_KEY_NOTE, OUT_OF_ROTATION, SIGN_IN_NEEDED, atLimit, feedStatus, readingLabel, shortLabel } from "./feedCard";

const win = (over: Partial<FeedWindow> = {}): FeedWindow => ({
  kind: "fiveHour",
  label: "5-hour",
  pct: 40,
  resetsAt: null,
  expectedPct: null,
  projectedExhaustionAt: null,
  willLastToReset: null,
  readAt: null,
  stale: false,
  group: null,
  ...over,
});

const account = (over: Partial<FeedAccount> = {}): FeedAccount => ({
  id: "codex:1",
  provider: "codex",
  num: 1,
  alias: "home",
  email: null,
  label: "home",
  plan: null,
  credential: "chatgpt",
  keyHint: null,
  active: false,
  signedIn: true,
  disabled: false,
  usageError: null,
  windows: [win()],
  extras: null,
  ...over,
});

describe("feed card words", () => {
  it("says why there is no reading, signed out first", () => {
    expect(feedStatus(account({ signedIn: false, disabled: true }), null)).toEqual({ text: SIGN_IN_NEEDED, warn: true });
    expect(feedStatus(account({ disabled: true }), null)).toEqual({ text: OUT_OF_ROTATION, warn: false });
    expect(feedStatus(account({ usageError: "rate limited" }), null)).toEqual({ text: "rate limited", warn: true });
    expect(feedStatus(account({ windows: [], credential: "api_key" }), null)?.text).toBe(API_KEY_NOTE);
    expect(feedStatus(account({ windows: [] }), null)?.text).toBe("No reading yet");
    expect(feedStatus(account({ windows: [win({ stale: true })] }), null)?.text).toBe("5-hour: last reading shown");
    const model = win({ group: "Gemini Pro", label: "Gemini Pro · 5-hour" });
    expect(feedStatus(account({ windows: [model] }), model)?.text).toBe("Closest to its limit: Gemini Pro");
    expect(feedStatus(account(), win())).toBeNull();
  });

  it("drops a model group from a window's label", () => {
    expect(shortLabel(win({ group: "Gemini Pro", label: "Gemini Pro · Week" }))).toBe("Week");
    expect(shortLabel(win())).toBe("5-hour");
  });

  it("marks a used-up window", () => {
    expect(atLimit(win({ pct: 100 }))).toBe(true);
    expect(atLimit(win({ pct: 99.5 }))).toBe(false);
    expect(atLimit(null)).toBe(false);
  });

  it("sums up a card for assistive technology", () => {
    expect(readingLabel("home", "Codex", 40.4, "5-hour", true)).toBe("home, Codex, 40% of 5-hour used, in use");
    expect(readingLabel("work", "Claude", 71, "Week", false)).toBe("work, Claude, 71% of Week used");
    expect(readingLabel("key", "Gemini", null, null, false)).toBe("key, Gemini, no reading");
  });
});
