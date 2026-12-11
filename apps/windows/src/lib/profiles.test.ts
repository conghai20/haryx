import { describe, expect, it } from "vitest";
import syncProfiles from "../../../../packages/contracts/haryx/sync-profiles.json";
import {
  canExport, exportArgs, parseServerList, saveArgs, serverArgs, serverCountText, uploadBlocked, type ProfileParts, type ServerProfile,
} from "./profiles";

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

const run = (stdout: string, ok = true) => ({ ok, status: ok ? 0 : 1, stdout, message: ok ? "" : "haryx failed" });
const entry = (name: string): ServerProfile => ({ name, bytes: 1024, pushedAt: 0 });

describe("profiles on the server", () => {
  it("reads the contract", () => {
    expect(parseServerList(run(JSON.stringify(syncProfiles)))).toEqual({ profiles: [{ name: "work", bytes: 48213, pushedAt: 1795600800 }] });
  });

  it("sorts by name", () => {
    const r = parseServerList(run(JSON.stringify({ profiles: [entry("b"), entry("a")] })));
    expect("profiles" in r && r.profiles.map((p) => p.name)).toEqual(["a", "b"]);
  });

  it("gives the CLI's words on failure", () => {
    expect(parseServerList(run('{"ok":false,"code":"locked","message":"Sync is locked"}', false))).toEqual({ error: "Sync is locked" });
    expect(parseServerList(run("", false))).toEqual({ error: "haryx failed" });
    expect(parseServerList(run("{}"))).toEqual({ error: "Unexpected answer from haryx sync profile list." });
  });

  it("builds the arguments macOS sends", () => {
    expect(serverArgs.list()).toEqual(["sync", "profile", "list", "--json"]);
    expect(serverArgs.push("work")).toEqual(["sync", "profile", "push", "work"]);
    expect(serverArgs.pull("work", false)).toEqual(["sync", "profile", "pull", "work"]);
    expect(serverArgs.pull("work", true)).toEqual(["sync", "profile", "pull", "work", "--force"]);
    expect(serverArgs.remove("work")).toEqual(["sync", "profile", "remove", "work"]);
  });

  it("refuses only a new name when the server is full", () => {
    const full = [entry("a"), entry("b"), entry("c")];
    expect(uploadBlocked("d", full)).toBe("The server keeps 3 profiles. Remove one under On the server to upload another.");
    expect(uploadBlocked("b", full)).toBeNull();
    expect(uploadBlocked("d", [entry("a"), entry("b")])).toBeNull();
    expect(uploadBlocked("d", [])).toBeNull();
  });

  it("says how full the server is", () => {
    expect(serverCountText([])).toBe("0 of 3 kept.");
    expect(serverCountText([entry("a"), entry("b"), entry("c")])).toBe("3 of 3 kept. Full: remove one to upload another.");
  });
});
