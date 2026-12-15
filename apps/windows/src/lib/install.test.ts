import { describe, expect, it } from "vitest";
import { adoptionPreview, TOOL_NAMES, installingText, isInstallTool } from "./install";

describe("install window tools", () => {
  it("compares a skill before adopting it", () => {
    expect(adoptionPreview("demo", "a/b")).toEqual(["ai", "profile", "agents", "adopt", "demo", "a/b", "--dry-run", "--json"]);
  });
  it("names each tool as the window title and backend do", () => {
    expect(TOOL_NAMES).toEqual({ claude: "Claude Code", gemini: "Gemini CLI", antigravity: "Antigravity CLI" });
  });

  it("says which tool is installing while it runs", () => {
    expect(installingText("gemini")).toBe("Installing Gemini CLI…");
    expect(installingText("claude")).toBe("Installing Claude Code…");
  });

  it("accepts only the tools the backend installs", () => {
    expect(isInstallTool("antigravity")).toBe(true);
    expect(isInstallTool("toString")).toBe(false);
    expect(isInstallTool(null)).toBe(false);
  });
});
