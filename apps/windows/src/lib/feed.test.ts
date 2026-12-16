import { describe, expect, it } from "vitest";
import feedJson from "../../../../packages/contracts/haryx/accounts-all.json";
import codexJson from "../../../../packages/contracts/haryx/accounts-codex.json";
import { parseCodexList } from "./codex";
import { seedOf } from "./accountActions";
import {
  antigravityListFrom,
  antigravityNext,
  antigravityQuota,
  badgeDiameter,
  codexListFrom,
  feedArgs,
  geminiListFrom,
  isUnknownCommand,
  legacyFeed,
  logoOf,
  mergeFeed,
  migrateOpenRow,
  parseFeed,
  providerName,
  secondWindow,
  shownProviders,
  foldedSummary,
  failFeed,
  inUseOf,
  mostLeft,
  tideWindow,
  tightestWindow,
  type Feed,
  parseCollapsed,
} from "./feed";

const feed = parseFeed(feedJson);

describe("parseFeed", () => {
  it("reads the contract fixture", () => {
    expect(feed.providers.map((p) => p.id)).toEqual(["claude", "gemini", "antigravity", "codex", "grok", "copilot", "zed", "kiro"]);
    const gemini = feed.providers.find((p) => p.id === "gemini");
    expect(gemini?.error).toBe("Gemini CLI is not installed");
    expect(feed.providers.find((p) => p.id === "antigravity")?.autoSwitch).toEqual({ on: true, threshold: null });
    const codex1 = feed.accounts.find((a) => a.id === "codex:1");
    expect(codex1).toMatchObject({ provider: "codex", num: 1, label: "home", plan: "plus", active: true, signedIn: true });
    expect(codex1?.windows.map((w) => [w.kind, w.pct])).toEqual([
      ["fiveHour", 40],
      ["sevenDay", 10],
    ]);
    expect(feed.accounts.find((a) => a.id === "antigravity:2")).toMatchObject({ signedIn: false, usageError: "not signed in" });
  });

  it("throws on anything but the envelope", () => {
    expect(() => parseFeed({ accounts: [] })).toThrow();
    expect(() => parseFeed(null)).toThrow();
  });
});

describe("windows", () => {
  it("leads with the highest use and keeps the other as the second line", () => {
    const claude3 = feed.accounts.find((a) => a.id === "claude:3")!;
    const lead = tightestWindow(claude3.windows);
    expect(lead?.kind).toBe("fiveHour");
    expect(secondWindow(claude3.windows, lead)?.kind).toBe("sevenDay");
    expect(tightestWindow([])).toBeNull();
  });

  it("keeps the first window on a tie and skips windows without a reading", () => {
    const w = (kind: string, pct: number | null) => ({ ...feed.accounts[0]!.windows[0]!, kind, pct });
    expect(tightestWindow([w("fiveHour", 40), w("sevenDay", 40)])?.kind).toBe("fiveHour");
    expect(tightestWindow([w("fiveHour", null), w("sevenDay", 3)])?.kind).toBe("sevenDay");
    expect(tightestWindow([w("fiveHour", 20), w("sevenDay", 70)])?.kind).toBe("sevenDay");
  });

  it("drops the reset from a window of unknown length, so it has no linear pace", () => {
    const week = feed.accounts[0]!.windows[1]!;
    const w = { ...week, kind: "other" };
    expect(tideWindow(w)?.resetsAt).toBeNull();
    expect(tideWindow(week)?.resetsAt).toBe("2026-11-25T11:00:00.497815+00:00");
  });
});

describe("stores' models from the feed", () => {
  it("hands Codex its list, decoded from extras", () => {
    const list = codexListFrom(feed);
    expect(list?.active).toBe(1);
    expect(list?.accounts.map((a) => [a.num, a.credential, a.keyHint])).toEqual([
      [1, "chatgpt", null],
      [2, "api_key", "abcd"],
    ]);
    expect(list?.accounts[0]?.usage?.fiveHour?.utilization).toBe(40);
  });

  it("gives nothing for a provider that failed to read", () => {
    expect(geminiListFrom(feed)).toBeNull();
  });

  it("rebuilds Antigravity's list and quota", () => {
    const list = antigravityListFrom(feed);
    expect(list?.autoSwitch).toBe(true);
    expect(list?.accounts.map((a) => a.signedIn)).toEqual([true, false]);
    const quota = antigravityQuota(feed);
    expect(quota.get(1)?.quota?.map((q) => [q.window, q.remainingFraction])).toEqual([
      ["weekly", 0.91],
      ["5h", 1],
    ]);
    expect(quota.get(2)).toEqual({ quota: null, error: "not signed in" });
    expect(antigravityNext(feed)).toBe(1);
  });
});

describe("mergeFeed", () => {
  it("replaces only the providers read", () => {
    const fresh: Feed = {
      providers: [{ ...feed.providers[3]!, active: 2 }],
      accounts: [],
    };
    const merged = mergeFeed(feed, fresh, ["codex"]);
    expect(merged.providers.map((p) => p.id)).toEqual(["claude", "gemini", "antigravity", "codex", "grok", "copilot", "zed", "kiro"]);
    expect(merged.providers[3]?.active).toBe(2);
    expect(merged.accounts.some((a) => a.provider === "codex")).toBe(false);
    expect(merged.accounts.some((a) => a.provider === "antigravity")).toBe(true);
    expect(mergeFeed(null, fresh, ["codex"])).toBe(fresh);
  });

  it("keeps a provider's last accounts when its fresh read failed", () => {
    const fresh: Feed = { providers: [{ ...feed.providers[3]!, error: "rate limited" }], accounts: [] };
    const merged = mergeFeed(feed, fresh, ["codex"]);
    expect(merged.providers[3]?.error).toBe("rate limited");
    expect(merged.accounts.filter((a) => a.provider === "codex")).toEqual(feed.accounts.filter((a) => a.provider === "codex"));
    expect(mergeFeed(feed, fresh, null).accounts.filter((a) => a.provider === "codex").length).toBeGreaterThan(0);
  });
});

describe("providers", () => {
  it("shows providers with accounts or an error, in order, minus the hidden", () => {
    const wave1 = ["grok", "copilot", "zed", "kiro"];
    expect(shownProviders(feed, [])).toEqual(["claude", "gemini", "antigravity", "codex", ...wave1]);
    expect(shownProviders(feed, ["gemini"])).toEqual(["claude", "antigravity", "codex", ...wave1]);
  });

  it("always shows Claude unless hidden, and Claude when nothing else is left", () => {
    expect(shownProviders(null, [])).toEqual(["claude"]);
    const codexOnly: Feed = { providers: feed.providers.filter((p) => p.id === "codex"), accounts: feed.accounts.filter((a) => a.provider === "codex") };
    expect(shownProviders(codexOnly, [])).toEqual(["claude", "codex"]);
    expect(shownProviders(codexOnly, ["claude"])).toEqual(["codex"]);
    expect(shownProviders(codexOnly, ["claude", "codex"])).toEqual(["claude"]);
  });

  it("puts a whole failed read on the providers read only, keeping their accounts", () => {
    const failed = failFeed(feed, ["codex"], "haryx failed");
    expect(failed.providers.find((p) => p.id === "codex")?.error).toBe("haryx failed");
    expect(failed.providers.find((p) => p.id === "codex")?.name).toBe("Codex");
    expect(failed.providers.find((p) => p.id === "antigravity")?.error).toBeNull();
    expect(failed.accounts.filter((a) => a.provider === "codex")).toEqual(feed.accounts.filter((a) => a.provider === "codex"));
    expect(shownProviders(failFeed(null, ["gemini", "codex"], "x"), [])).toEqual(["claude", "gemini", "codex"]);
  });

  it("stands a provider for its active account, else the one with the most left", () => {
    const codex = feed.accounts.filter((a) => a.provider === "codex");
    expect(inUseOf(codex)?.active).toBe(true);
    const w = (pct: number) => [{ ...codex[0]!.windows[0]!, pct }];
    const idle = (num: number, pct: number | null, signedIn = true) => ({ ...codex[0]!, id: `x:${num}`, num, active: false, signedIn, windows: pct == null ? [] : w(pct) });
    expect(inUseOf([idle(1, 80), idle(2, 30), idle(3, 30)])?.num).toBe(2);
    expect(mostLeft([idle(1, 10, false), idle(2, 60)])?.num).toBe(2);
    expect(inUseOf([idle(1, null, false), idle(2, null)])?.num).toBe(2);
    expect(inUseOf([idle(1, null, false)])?.num).toBe(1);
    expect(inUseOf([])).toBeNull();
  });

  it("sums up a folded section from each account's tightest window", () => {
    expect(foldedSummary([100, 120, 95, 90, 89, null])).toBe("2 at limit · 2 near limit");
    expect(foldedSummary([100])).toBe("1 at limit");
    expect(foldedSummary([91, undefined])).toBe("1 near limit");
    expect(foldedSummary([10, 89.9, null])).toBeNull();
    expect(foldedSummary([])).toBeNull();
  });

  it("names and draws a provider it does not know from the feed", () => {
    const other: Feed = { ...feed, providers: [...feed.providers, { ...feed.providers[3]!, id: "qwen", name: "Qwen" }] };
    expect(providerName("qwen", other)).toBe("Qwen");
    expect(providerName("codex")).toBe("Codex");
    expect(logoOf("qwen")).toBe("provider");
    expect(logoOf("gemini")).toBe("gemini");
  });

  it("sizes the badge from the mascot", () => {
    expect(badgeDiameter(18)).toBe(10);
    expect(badgeDiameter(12)).toBe(10);
    expect(badgeDiameter(72)).toBe(30);
    expect(badgeDiameter(96)).toBe(40);
  });

  it("builds the poll's arguments", () => {
    expect(feedArgs(["gemini", "codex"])).toEqual(["ai", "accounts", "--only", "gemini,codex", "--json"]);
    expect(feedArgs(null)).toEqual(["ai", "accounts", "--json"]);
  });

  it("knows an older haryx by clap's words", () => {
    expect(isUnknownCommand("error: unrecognized subcommand 'accounts'")).toBe(true);
    expect(isUnknownCommand("error: unexpected argument '--only' found")).toBe(true);
    expect(isUnknownCommand("error: invalid subcommand")).toBe(true);
    expect(isUnknownCommand("Unknown command: accounts")).toBe(true);
    expect(isUnknownCommand("Gemini CLI is not installed")).toBe(false);
  });
});

describe("migrateOpenRow", () => {
  it("maps the tabbed version's Google to Antigravity when it has an account, else Gemini", () => {
    expect(migrateOpenRow("google", true)).toBe("antigravity");
    expect(migrateOpenRow("google", false)).toBe("gemini");
  });

  it("keeps every other value and defaults to Claude", () => {
    for (const id of ["claude", "codex", "gemini", "antigravity"]) expect(migrateOpenRow(id, true)).toBe(id);
    expect(migrateOpenRow(null, true)).toBe("claude");
  });

  it("is idempotent", () => {
    const once = migrateOpenRow("google", true);
    expect(migrateOpenRow(once, false)).toBe(once);
  });
});

describe("legacyFeed", () => {
  it("draws an older haryx's per-provider lists in the feed's shape", () => {
    const old = legacyFeed({
      codex: parseCodexList(codexJson),
      gemini: null,
      antigravity: {
        accounts: [{ num: 1, alias: null, email: "a@g.com", signedIn: true, profile: "" }],
        autoSwitch: false,
        usage: new Map([[1, { quota: [{ group: "Gemini", window: "weekly", remainingFraction: 0.75, resetTime: null }], error: null }]]),
      },
    });
    expect(old.providers.map((p) => p.id)).toEqual(["antigravity", "codex"]);
    const agy = old.accounts.find((a) => a.id === "antigravity:1");
    expect(agy?.label).toBe("a@g.com");
    expect(agy?.windows.map((w) => [w.kind, w.pct, w.label])).toEqual([["sevenDay", 25, "Gemini · Week"]]);
    const codex1 = old.accounts.find((a) => a.id === "codex:1");
    expect(codex1?.windows.map((w) => w.kind)).toEqual(["fiveHour", "sevenDay"]);
    expect(tightestWindow(codex1!.windows)?.kind).toBe("fiveHour");
  });
});

describe("collapsed providers", () => {
  it("reads only a list of ids, anything else as none", () => {
    expect(parseCollapsed('["codex","claude"]')).toEqual(["codex", "claude"]);
    expect(parseCollapsed('["codex",3]')).toEqual(["codex"]);
    expect(parseCollapsed("{}")).toEqual([]);
    expect(parseCollapsed("not json")).toEqual([]);
    expect(parseCollapsed(null)).toEqual([]);
  });
});

describe("mascot keys", () => {
  const base = { id: "", alias: null, label: "", plan: null, credential: null, active: false, signedIn: true, disabled: false, windows: [], usageError: null, extras: null };
  it("match macOS's, so a chosen mascot syncs between the apps", () => {
    expect(seedOf({ ...base, provider: "gemini", num: 2, email: null, keyHint: "1234" })).toBe("gemini|2");
    expect(seedOf({ ...base, provider: "codex", num: 1, email: "a@x.com", keyHint: null })).toBe("codex|a@x.com");
    expect(seedOf({ ...base, provider: "codex", num: 2, email: null, keyHint: "abcd" })).toBe("codex|key-abcd");
    expect(seedOf({ ...base, provider: "codex", num: 3, email: null, keyHint: null })).toBe("codex|num-3");
    expect(seedOf({ ...base, provider: "antigravity", num: 4, email: null, keyHint: null })).toBe("antigravity|4");
  });
});
