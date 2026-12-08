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
  tideWindow,
  tightestWindow,
  type Feed,
  parseCollapsed,
} from "./feed";

const feed = parseFeed(feedJson);

describe("parseFeed", () => {
  it("reads the contract fixture", () => {
    expect(feed.providers.map((p) => p.id)).toEqual(["claude", "gemini", "antigravity", "codex"]);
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
    expect(merged.providers.map((p) => p.id)).toEqual(["claude", "gemini", "antigravity", "codex"]);
    expect(merged.providers[3]?.active).toBe(2);
    expect(merged.accounts.some((a) => a.provider === "codex")).toBe(false);
    expect(merged.accounts.some((a) => a.provider === "antigravity")).toBe(true);
    expect(mergeFeed(null, fresh, ["codex"])).toBe(fresh);
  });
});

describe("providers", () => {
  it("shows providers with accounts or an error, in order, minus the hidden", () => {
    expect(shownProviders(feed, [], 2)).toEqual(["claude", "gemini", "antigravity", "codex"]);
    expect(shownProviders(feed, ["gemini"], 0)).toEqual(["antigravity", "codex"]);
    expect(shownProviders(null, [], 0)).toEqual([]);
  });

  it("names and draws a provider it does not know from the feed", () => {
    const other: Feed = { ...feed, providers: [...feed.providers, { ...feed.providers[3]!, id: "qwen", name: "Qwen" }] };
    expect(providerName("qwen", other)).toBe("Qwen");
    expect(providerName("codex")).toBe("Codex");
    expect(logoOf("qwen")).toBe("provider");
    expect(logoOf("gemini")).toBe("gemini");
  });

  it("sizes the badge from the mascot", () => {
    expect(badgeDiameter(18)).toBe(8);
    expect(badgeDiameter(72)).toBe(30);
    expect(badgeDiameter(96)).toBe(40);
  });

  it("builds the poll's arguments", () => {
    expect(feedArgs(["gemini", "codex"])).toEqual(["ai", "accounts", "--only", "gemini,codex", "--json"]);
    expect(feedArgs(null)).toEqual(["ai", "accounts", "--json"]);
  });

  it("knows an older haryx by clap's words", () => {
    expect(isUnknownCommand("error: unrecognized subcommand 'accounts'")).toBe(true);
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
