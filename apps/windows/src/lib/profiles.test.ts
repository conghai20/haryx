import { describe, expect, it } from "vitest";
import { canExport, exportArgs, saveArgs, type ProfileParts } from "./profiles";

const defaults: ProfileParts = { history: true, bundle: false, credentials: false, claudeJson: false, signed: false, cache: false, dirs: [] };

describe("profile args", () => {
  it("exports redacted by default", () => {
    expect(exportArgs("work", "C:\\w.haryx-profile", defaults, false)).toEqual([
      "ai", "profile", "export", "work", "C:\\w.haryx-profile", "--secrets", "redact", "--plugins", "ref",
    ]);
  });

  it("exports encrypted with credentials", () => {
    const args = exportArgs("work", "f", { ...defaults, credentials: true, history: false }, true);
    expect(args).toEqual(["ai", "profile", "export", "work", "f", "--no-history", "--credentials", "--secrets", "encrypt", "--plugins", "ref"]);
  });

  it("saves with parts and force", () => {
    expect(saveArgs("w", { ...defaults, bundle: true, dirs: ["D:\\x"], cache: true }, true)).toEqual([
      "ai", "profile", "save", "w", "--cache", "--include-dir", "D:\\x", "--plugins", "bundle", "--force",
    ]);
  });
});

describe("canExport", () => {
  it("allows a plain redacted export", () => expect(canExport(defaults, false, "", "")).toBe(true));
  it("refuses credentials without encryption", () => expect(canExport({ ...defaults, credentials: true }, false, "", "")).toBe(false));
  it("needs 8+ characters", () => expect(canExport(defaults, true, "short", "short")).toBe(false));
  it("needs both passphrases to match", () => expect(canExport(defaults, true, "longenough", "longenougH")).toBe(false));
  it("allows a matching passphrase", () => expect(canExport({ ...defaults, credentials: true }, true, "longenough", "longenough")).toBe(true));
});
