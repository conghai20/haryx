import { describe, expect, it } from "vitest";
import { ADD_ACTIONS, addProviders, addRoute, parseAddRoute } from "./addMenu";

describe("add menu", () => {
  it("lists every provider in order, skipping the ones hidden in Preferences", () => {
    expect(addProviders([])).toEqual(["claude", "gemini", "antigravity", "codex", "grok", "copilot", "zed", "kiro"]);
    expect(addProviders(["gemini", "claude", "zed"])).toEqual(["antigravity", "codex", "grok", "copilot", "kiro"]);
    expect(addProviders(["claude", "gemini", "antigravity", "codex", "grok", "copilot", "zed", "kiro"])).toEqual([]);
  });

  it("uses the labels both apps share", () => {
    const labels = (id: string) => ADD_ACTIONS[id]?.map((e) => e.label);
    expect(labels("claude")).toEqual(["Sign In New Account…", "Add Current Claude Login…", "Add Setup Token or API Key…"]);
    expect(labels("gemini")).toEqual(["Add Gemini API Key…", "Add Vertex Project…"]);
    expect(labels("antigravity")).toEqual(["Add Google Account…"]);
    expect(labels("codex")).toEqual(["Sign In with ChatGPT…", "Sign In with a Device Code…", "Add OpenAI API Key…", "Save Codex's Current Sign-In"]);
  });

  it("routes a dialog to the dashboard and reads it back, ignoring panes and unknown adds", () => {
    expect(addRoute("gemini-vertex")).toBe("add-gemini-vertex");
    expect(parseAddRoute(addRoute("claude-token"))).toBe("claude-token");
    expect(parseAddRoute("add-codex-key")).toBe("codex-key");
    expect(parseAddRoute("accounts")).toBeNull();
    expect(parseAddRoute("add-qwen")).toBeNull();
    expect(parseAddRoute(null)).toBeNull();
  });
});
