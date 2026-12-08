import { describe, expect, it } from "vitest";
import listJson from "../../../../packages/contracts/haryx/antigravity-list.json";
import usageJson from "../../../../packages/contracts/haryx/antigravity-usage.json";
import {
  addArgs,
  antigravityName,
  antigravitySignInTitle,
  leadAccount,
  parseAntigravityList,
  parseAntigravityUsage,
  percentLeft,
  quotaTier,
  resetsIn,
  resetLabel,
  tightest,
  windowLabel,
  type Quota,
} from "./antigravity";
import { aliasArgs, doctorProblem } from "./gemini";

const quota = (over: Partial<Quota>): Quota => ({
  group: "Gemini Models",
  window: "weekly",
  remainingFraction: 0.5,
  resetTime: null,
  ...over,
});

describe("antigravity", () => {
  it("reads the list contract", () => {
    const [one, two] = parseAntigravityList(listJson).accounts;
    expect(one).toEqual({
      num: 1,
      alias: "personal",
      email: "someone@gmail.com",
      signedIn: true,
      profile: "/Users/someone/.gemini/haryx-agy-1",
    });
    expect(two).toMatchObject({ num: 2, alias: null, email: null, signedIn: false });
  });

  it("refuses output that is not an account list", () => {
    expect(() => parseAntigravityList({ ok: false })).toThrow(/account list/);
    expect(() => parseAntigravityList(null)).toThrow();
    expect(() => parseAntigravityList({ accounts: [{ alias: "x" }] })).toThrow(/number/);
    expect(() => parseAntigravityUsage({})).toThrow(/quota list/);
  });

  it("reads the usage contract by account", () => {
    const { quota: usage, next } = parseAntigravityUsage(usageJson);
    expect(usage.get(1)?.quota).toHaveLength(2);
    expect(usage.get(1)?.error).toBeNull();
    expect(usage.get(2)).toEqual({ quota: null, error: "not signed in" });
    expect(usage.get(3)).toBeUndefined();
    expect(next).toBe(1);
    expect(parseAntigravityUsage({ accounts: [] }).next).toBeNull();
  });

  it("reads auto-switch, off when an older CLI prints none", () => {
    expect(parseAntigravityList(listJson).autoSwitch).toBe(true);
    expect(parseAntigravityList({ accounts: [] }).autoSwitch).toBe(false);
  });

  it("leads with next, else the first signed in, else the first", () => {
    const [one, two] = parseAntigravityList(listJson).accounts;
    expect(leadAccount([one!, two!], 2)).toBe(two);
    expect(leadAccount([two!, one!], null)).toBe(one);
    expect(leadAccount([two!], 9)).toBe(two);
    expect(leadAccount([], 1)).toBeNull();
  });

  it("reads low quota as warn and none as the limit", () => {
    expect(quotaTier(null)).toBe("ok");
    expect(quotaTier(quota({ remainingFraction: 0.5 }))).toBe("ok");
    expect(quotaTier(quota({ remainingFraction: 0.1 }))).toBe("warn");
    expect(quotaTier(quota({ remainingFraction: 0 }))).toBe("limit");
    expect(resetsIn("2026-12-08T00:00:00Z", Date.parse("2026-12-04T00:00:00Z"))).toBe("resets in 4 days");
    expect(resetsIn(null, 0)).toBeNull();
  });

  it("picks the window with the least left", () => {
    expect(tightest([quota({ remainingFraction: 0.9 }), quota({ window: "5h", remainingFraction: 0.3 })])?.window).toBe("5h");
    expect(tightest(null)).toBeNull();
  });

  it("names accounts by alias, else by number", () => {
    const [one, two] = parseAntigravityList(listJson).accounts;
    expect(antigravityName(one!)).toBe("personal");
    expect(antigravityName(two!)).toBe("Account 2");
    expect(antigravitySignInTitle(one!)).toBe("Sign In to Antigravity (personal)");
    expect(antigravitySignInTitle(two!)).toBe("Sign In to Antigravity (Account 2)");
  });

  it("labels the local reset time and the quota left", () => {
    // Built from local parts, so the label is the same in every time zone.
    const monday = new Date(2026, 11, 7, 6, 15).toISOString();
    expect(new Date(monday).getDay()).toBe(1);
    expect(resetLabel(monday)).toBe("Mon 06:15");
    expect(resetLabel(null)).toBeNull();
    expect(percentLeft(quota({ remainingFraction: 0.91 }))).toBe(91);
    expect(resetLabel("not a date")).toBeNull();
    expect(percentLeft(quota({ remainingFraction: 1.4 }))).toBe(100);
    expect(percentLeft(quota({ remainingFraction: -0.2 }))).toBe(0);
    expect(windowLabel("weekly")).toBe("Weekly");
    expect(windowLabel("5h")).toBe("5-hour");
    expect(windowLabel("daily")).toBe("daily");
  });

  it("labels the fixture's quota", () => {
    const [weekly, hourly] = parseAntigravityUsage(usageJson).quota.get(1)!.quota!;
    expect(percentLeft(weekly!)).toBe(91);
    expect(resetLabel(weekly!.resetTime)).toMatch(/^(Sun|Mon|Tue|Wed|Thu|Fri|Sat) \d\d:\d\d$/);
    expect(percentLeft(hourly!)).toBe(100);
    expect(resetLabel(hourly!.resetTime)).toBeNull();
  });

  it("builds argv", () => {
    expect(addArgs(" personal ")).toEqual(["ai", "--provider", "antigravity", "add", "--alias", "personal", "--json"]);
    expect(addArgs("")).toEqual(["ai", "--provider", "antigravity", "add", "--json"]);
    expect(aliasArgs(2, "", ["ai", "--provider", "antigravity"])).toEqual([
      "ai", "--provider", "antigravity", "alias", "2", "--unset", "--json",
    ]);
  });

  it("says what the doctor found", () => {
    const d = { installed: true, supported: true, version: "1.2.0", minVersion: "1.0.0" };
    expect(doctorProblem(d, "Antigravity CLI")).toBeNull();
    expect(doctorProblem({ ...d, installed: false }, "Antigravity CLI")).toBe("Antigravity CLI is not installed.");
    expect(doctorProblem({ ...d, version: "0.9.0", supported: false }, "Antigravity CLI")).toBe(
      "Antigravity CLI 0.9.0 is older than 1.0.0, the oldest HaryX supports.",
    );
  });
});
