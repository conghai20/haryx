import { describe, expect, it } from "vitest";
import listJson from "../../../../packages/contracts/haryx/accounts-codex.json";
import usageJson from "../../../../packages/contracts/haryx/usage-report-codex.json";
import sessionsJson from "../../../../packages/contracts/haryx/sessions-codex.json";
import {
  handoffTargets,
  THRESHOLD_MAX,
  THRESHOLD_MIN,
  THRESHOLD_STEP,
  validThreshold,
  parseCodexSessions,
  sessionDetail,
  sessionOwner,
  sessionsArgs,
  sessionTitle,
  unknownSignIn,
  type CodexSession,
  addKeyArgs,
  asUsageWindow,
  codexIdentity,
  codexKind,
  codexLeft,
  codexName,
  codexProblem,
  codexUsageLabel,
  forecastLine,
  isSessionId,
  parseCodexAccount,
  parseCodexList,
  parseDoctor,
  parseSwitched,
  resetsIn,
  restartHeldBack,
  sourceLabel,
  switchArgs,
  usageArgs,
  type CodexAccount,
  type CodexUsage,
} from "./codex";

/** The fixture's two accounts: `home` (ChatGPT Plus, active) and an API key. */
function fixture(): [CodexAccount, CodexAccount] {
  const [home, key] = parseCodexList(listJson).accounts;
  if (!home || !key) throw new Error("fixture has two accounts");
  return [home, key];
}

describe("parseCodexList", () => {
  it("reads the contract fixture", () => {
    const list = parseCodexList(listJson);
    expect(list.active).toBe(1);
    expect(list.accounts).toHaveLength(2);
    const [home, key] = fixture();
    expect(home).toMatchObject({ num: 1, alias: "home", active: true, credential: "chatgpt", plan: "plus", signedIn: true });
    expect(home.usage?.fiveHour).toMatchObject({ utilization: 40, source: "log", willLastToReset: true, expectedPct: 44.4 });
    expect(home.usage?.sevenDay?.resetsAt).toBe("2026-12-03T21:20:00Z");
    expect(key).toMatchObject({ credential: "api_key", keyHint: "abcd", usage: null, email: null });
  });

  it("throws without an account list and on an account without a number", () => {
    expect(() => parseCodexList({})).toThrow();
    expect(() => parseCodexList({ accounts: [{ alias: "x" }] })).toThrow();
  });

  it("is lenient about everything else", () => {
    const a = parseCodexAccount({ num: 4, usage: { fiveHour: "junk" } });
    expect(a).toMatchObject({ credential: "chatgpt", signedIn: true, alias: null });
    expect(a.usage).toEqual({ fiveHour: null, sevenDay: null });
    expect(parseCodexAccount({ num: 5, signedIn: false }).signedIn).toBe(false);
  });
});

describe("names and kinds", () => {
  const [home, key] = fixture();
  it("names by alias, then email, then number", () => {
    expect(codexName(home)).toBe("home");
    expect(codexName({ ...home, alias: null })).toBe("alice@example.com");
    expect(codexName(key)).toBe("Account 2");
  });
  it("keys alerts by identity as the backend does", () => {
    expect(codexIdentity(home)).toBe("alice@example.com");
    expect(codexIdentity(key)).toBe("key-abcd");
    expect(codexIdentity({ num: 7, email: null, keyHint: null })).toBe("slot-7");
  });
  it("describes the credential", () => {
    expect(codexKind(home)).toBe("ChatGPT Plus");
    expect(codexKind({ credential: "chatgpt", plan: null, keyHint: null })).toBe("ChatGPT");
    expect(codexKind({ credential: "chatgpt", plan: "gold", keyHint: null })).toBe("ChatGPT Gold");
    expect(codexKind(key)).toBe("API key …abcd");
  });
});

describe("readings", () => {
  const [home, key] = fixture();
  const readAt = Date.parse("2026-11-29T03:26:40Z");

  it("maps a window onto the Tide Staff's shape", () => {
    expect(asUsageWindow(home.usage?.fiveHour)).toMatchObject({ pct: 40, expectedPct: 44.4, aheadOfPace: false });
    expect(asUsageWindow(null)).toBeNull();
  });
  it("counts down to the reset", () => {
    expect(resetsIn("2026-11-29T06:13:20Z", readAt)).toBe("in 2h 47m");
    expect(resetsIn("2026-12-03T21:20:00Z", readAt)).toBe("in 4d 17h");
    expect(resetsIn("2026-11-29T03:00:00Z", readAt)).toBe("now");
    expect(resetsIn(null, readAt)).toBeNull();
  });
  it("says where the reading came from", () => {
    expect(sourceLabel(home.usage?.fiveHour, readAt + 5 * 60_000)).toContain("5 min ago");
    expect(sourceLabel(home.usage?.fiveHour, readAt)).toContain("session logs");
  });
  it("forecasts the run-out", () => {
    expect(forecastLine(home.usage?.fiveHour, () => "x")).toEqual({ text: "Lasts to the reset", warn: false });
    const five = home.usage?.fiveHour;
    if (!five) throw new Error("fixture has a 5-hour reading");
    const w = { ...five, willLastToReset: false, projectedExhaustionAt: "2026-11-29T05:00:00Z" };
    expect(forecastLine(w, () => "at 05:00")).toEqual({ text: "Runs out at 05:00, before the reset", warn: true });
    expect(forecastLine({ ...w, willLastToReset: null }, () => null)).toBeNull();
  });
  it("leads the row with the tighter window's headroom", () => {
    expect(codexLeft(home)).toBe(60);
    expect(codexLeft(key)).toBeNull();
  });
});

describe("usage report", () => {
  it("reads the contract fixture with Codex's token kinds", () => {
    const r = usageJson as CodexUsage;
    expect(r.provider).toBe("codex");
    expect(r.estimate).toBe(true);
    expect(r.rows[0]?.cachedInput).toBe(15120000);
    expect(r.total.reasoning).toBe(263000);
  });
  it("names account rows from the list", () => {
    const accounts = parseCodexList(listJson).accounts;
    expect(codexUsageLabel("1", accounts)).toBe("1. home");
    expect(codexUsageLabel("2", accounts)).toBe("Account 2");
    expect(codexUsageLabel("9", accounts)).toBe("Account 9");
    expect(codexUsageLabel("unknown", accounts)).toBe("Unknown account");
  });
});

describe("commands", () => {
  it("keeps keys out of argv", () => {
    expect(addKeyArgs(" api ")).toEqual(["ai", "--provider", "codex", "add-key", "-", "--alias", "api", "--json"]);
    expect(addKeyArgs("")).toEqual(["ai", "--provider", "codex", "add-key", "-", "--json"]);
  });
  it("builds switch and usage", () => {
    expect(switchArgs(2)).toEqual(["ai", "--provider", "codex", "switch", "2", "--json"]);
    expect(usageArgs("model", "7d")).toEqual(["ai", "--provider", "codex", "usage", "--by", "model", "--since", "7d", "--json"]);
  });
  it("reads the switch result and its running-Codex warning", () => {
    const warning = "Codex sessions already running stay on home until restarted.";
    const none = { helper: null, helperSessions: [] };
    expect(parseSwitched({ active: 2, savedNew: null, warning })).toEqual({ active: 2, savedNew: null, warning, ...none });
    expect(parseSwitched({ active: 1 })).toEqual({ active: 1, savedNew: null, warning: null, ...none });
    const held = parseSwitched({ active: 1, helper: "waiting", helperSessions: ["codex", 3, "Codex app"] });
    expect(held.helperSessions).toEqual(["codex", "Codex app"]);
    expect(restartHeldBack(held)).toBe(true);
    expect(restartHeldBack(parseSwitched({ active: 1, helper: "restarted" }))).toBe(false);
  });
  it("accepts only session ids for handoff", () => {
    expect(isSessionId("0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b")).toBe(true);
    expect(isSessionId("")).toBe(false);
    expect(isSessionId("x; rm -rf")).toBe(false);
    expect(isSessionId("my_session-2")).toBe(true);
    expect(isSessionId("-c")).toBe(false);
    expect(isSessionId("--config=x")).toBe(false);
    expect(isSessionId("_x")).toBe(false);
    expect(isSessionId("a".repeat(81))).toBe(false);
  });
});

describe("doctor", () => {
  it("reports what blocks switching", () => {
    expect(codexProblem(null)).toBeNull();
    expect(codexProblem(parseDoctor({ installed: true, store: "file" }))).toBeNull();
    expect(codexProblem(parseDoctor({ installed: false }))).toBe("Codex CLI is not installed.");
    expect(codexProblem(parseDoctor({ installed: true, store: "ephemeral" }))).toContain("ephemeral");
    expect(codexProblem(parseDoctor({ installed: true, storeError: "bad toml" }))).toContain("bad toml");
  });
});

describe("Codex sessions", () => {
  it("reads the contract fixture", () => {
    const [stuck, other] = parseCodexSessions(sessionsJson) as [CodexSession, CodexSession];
    expect(stuck.limitReached).toBe(true);
    expect(stuck.account).toEqual({ num: 1, alias: "home", email: "alice@example.com" });
    expect(stuck.model).toBe("gpt-5.5-codex");
    expect(stuck.limits?.fiveHour?.utilization).toBe(100);
    expect(sessionTitle(stuck)).toBe("app");
    expect(sessionOwner(stuck)).toBe("home");
    expect(other.limitReached).toBe(false);
    expect(other.account).toBeNull();
    expect(other.limits).toBeNull();
    expect(sessionOwner(other)).toBe("Unknown account");
  });

  it("drops rows without an id and rejects a missing list", () => {
    expect(parseCodexSessions({ sessions: [{}, { id: "0199-a" }] }).map((s) => s.id)).toEqual(["0199-a"]);
    expect(sessionTitle(parseCodexSessions({ sessions: [{ id: "0199a1b2-0000-7000" }] })[0]!)).toBe("0199a1b2-0000");
    expect(() => parseCodexSessions({})).toThrow();
  });

  it("continues only on other signed-in accounts", () => {
    const accounts = parseCodexList(listJson).accounts;
    const signedIn = accounts.filter((a) => a.signedIn).map((a) => a.num);
    expect(handoffTargets({ account: null }, accounts).map((a) => a.num)).toEqual(signedIn);
    const first = accounts[0]!;
    expect(handoffTargets({ account: first }, accounts).map((a) => a.num)).not.toContain(first.num);
  });

  it("describes a row as macOS does", () => {
    const [stuck] = parseCodexSessions(sessionsJson) as [CodexSession];
    const now = Date.parse(stuck.updatedAt!) + 7_200_000;
    expect(sessionDetail(stuck, now, () => "2 hr ago")).toBe("home · gpt-5.5-codex · 2 hr ago · /Users/alice/code/app");
  });

  it("asks the CLI for a bounded list", () => {
    expect(sessionsArgs(10)).toEqual(["ai", "--provider", "codex", "sessions", "--limit", "10", "--json"]);
  });
});

describe("unknown live sign-in", () => {
  it("names it only for repair's unknown result", () => {
    expect(unknownSignIn({ result: "unknown", email: "new@example.com" })).toContain("new@example.com");
    expect(unknownSignIn({ result: "unknown" })).toContain("an account");
    expect(unknownSignIn({ result: "clean" })).toBeNull();
    expect(unknownSignIn(null)).toBeNull();
  });
});

describe("auto-switch threshold", () => {
  it("takes whole numbers from 50 to 100, stepping by 5", () => {
    expect([THRESHOLD_MIN, THRESHOLD_MAX, THRESHOLD_STEP]).toEqual([50, 100, 5]);
    expect(validThreshold(50)).toBe(true);
    expect(validThreshold(85)).toBe(true);
    expect(validThreshold(100)).toBe(true);
    expect(validThreshold(49)).toBe(false);
    expect(validThreshold(101)).toBe(false);
    expect(validThreshold(72.5)).toBe(false);
    expect(validThreshold(Number.NaN)).toBe(false);
  });
});
