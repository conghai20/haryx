import { afterEach, describe, expect, it, vi } from "vitest";
import listJson from "../../../../packages/contracts/haryx/gemini-list.json";
import reportJson from "../../../../packages/contracts/haryx/usage-report.json";
import {
  addKeyArgs,
  addVertexArgs,
  aliasArgs,
  doctorProblem,
  geminiKind,
  geminiName,
  loadProvider,
  parseGeminiList,
  saveProvider,
  usageAccountLabel,
  type GeminiAccount,
  type GeminiDoctor,
  type GeminiUsage,
} from "./gemini";

const doctor = (over: Partial<GeminiDoctor>): GeminiDoctor => ({
  provider: "gemini",
  installed: true,
  path: "/usr/local/bin/gemini",
  version: "0.26.0",
  supported: true,
  minVersion: "0.25.0",
  install: "npm install -g @google/gemini-cli",
  accounts: 0,
  ...over,
});

describe("gemini", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("reads the list contract", () => {
    const list = parseGeminiList(listJson);
    expect(list.active).toBe(1);
    expect(list.accounts).toHaveLength(2);
    const [key, vertex] = list.accounts as [GeminiAccount, GeminiAccount];
    expect(key).toMatchObject({ num: 1, alias: "work", credential: "api_key", keyHint: "1234", active: true });
    expect(vertex).toMatchObject({ num: 2, alias: null, credential: "vertex", keyHint: null, active: false });
    expect(vertex.vertex).toEqual({ project: "my-proj", location: "us-central1" });
  });

  it("refuses output that is not an account list", () => {
    expect(() => parseGeminiList({ ok: false })).toThrow(/account list/);
    expect(() => parseGeminiList(null)).toThrow();
    expect(() => parseGeminiList({ accounts: [{ alias: "x" }] })).toThrow(/number/);
    expect(parseGeminiList({ accounts: [] }).active).toBeNull();
  });

  it("reads a usage report with its provider", () => {
    const report = { ...reportJson, provider: "gemini" } as GeminiUsage;
    expect(report.provider).toBe("gemini");
    expect(report.pricesAsOf).toBeTruthy();
    expect(report.total.tokens).toBeGreaterThan(0);
  });

  it("names and describes each kind of account", () => {
    const [key, vertex] = parseGeminiList(listJson).accounts as [GeminiAccount, GeminiAccount];
    expect(geminiName(key)).toBe("work");
    expect(geminiName(vertex)).toBe("Account 2");
    expect(geminiKind(key)).toBe("API key …1234");
    expect(geminiKind(vertex)).toBe("Vertex my-proj (us-central1)");
    expect(geminiKind({ ...vertex, keyHint: "abcd" })).toBe("Vertex my-proj (us-central1), key …abcd");
  });

  it("builds argv with keys only on stdin", () => {
    expect(addKeyArgs(" work ")).toEqual(["ai", "--provider", "gemini", "add-key", "-", "--alias", "work", "--json"]);
    expect(addKeyArgs("")).toEqual(["ai", "--provider", "gemini", "add-key", "-", "--json"]);
    expect(addVertexArgs("p", "us-central1", true, "")).toEqual([
      "ai", "--provider", "gemini", "add-vertex", "--project", "p", "--location", "us-central1", "--key", "-", "--json",
    ]);
    expect(addVertexArgs("p", "eu", false, "dev")).not.toContain("--key");
    expect(aliasArgs(3, "dev")).toEqual(["ai", "--provider", "gemini", "alias", "3", "dev", "--json"]);
    expect(aliasArgs(3, "  ")).toEqual(["ai", "--provider", "gemini", "alias", "3", "--unset", "--json"]);
  });

  it("says what the doctor found", () => {
    expect(doctorProblem(doctor({}))).toBeNull();
    expect(doctorProblem(doctor({ installed: false, supported: false, version: null }))).toBe("Gemini CLI is not installed.");
    expect(doctorProblem(doctor({ version: "0.20.1", supported: false }))).toBe(
      "Gemini CLI 0.20.1 is older than 0.25.0, the oldest HaryX supports.",
    );
    expect(doctorProblem(doctor({ version: null, supported: false }))).toBe(
      "Gemini CLI is older than 0.25.0, the oldest HaryX supports.",
    );
  });

  it("names usage rows by account", () => {
    const accounts = parseGeminiList(listJson).accounts;
    expect(usageAccountLabel("1", accounts)).toBe("1. work");
    expect(usageAccountLabel("2", accounts)).toBe("Account 2");
    expect(usageAccountLabel("7", accounts)).toBe("Account 7");
  });

  it("remembers the provider, and falls back to Claude without storage", () => {
    const items = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => items.get(k) ?? null,
      setItem: (k: string, v: string) => items.set(k, v),
    });
    expect(loadProvider()).toBe("claude");
    saveProvider("google");
    expect(loadProvider()).toBe("google");
    items.set("haryx.aiProvider", "antigravity");
    expect(loadProvider()).toBe("google");
    items.set("haryx.aiProvider", "gemini");
    expect(loadProvider()).toBe("google");
    vi.stubGlobal("localStorage", {
      getItem: () => {
        throw new Error("blocked");
      },
      setItem: () => {
        throw new Error("blocked");
      },
    });
    expect(loadProvider()).toBe("claude");
    expect(() => saveProvider("google")).not.toThrow();
  });
});
