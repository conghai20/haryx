import { describe, expect, it } from "vitest";
import fixture from "../../../../packages/contracts/haryx/brain-status.json";
import {
  aheadBehindText,
  authLabel,
  canSetUp,
  errorFix,
  flyoutStateText,
  lastSyncText,
  lfsText,
  obsidianButton,
  parseBrainStatus,
  repoLabel,
  stateLabel,
} from "./brain";

const NOW = Date.parse("2026-12-14T09:14:03Z");

describe("brain status", () => {
  it("decodes the contract fixture", () => {
    const s = parseBrainStatus(fixture);
    expect(s).toMatchObject({
      configured: true,
      path: "/Users/me/Documents/Personal Vault",
      state: "conflict",
      ahead: 2,
      behind: 0,
      conflicts: ["inbox/2026-12-14 Standup.md"],
      auth: "gh",
      schedule: "on",
      agentsLinked: ["claude-code", "codex"],
      agentsSkipped: [{ agent: "cursor", reason: "cannot write ~/.cursor/skills: permission denied" }],
      lfsBytes: 52428800,
      obsidian: "registered",
      failedSyncs: 0,
      error: null,
    });
  });

  it("reads a not-configured status and unknown values safely", () => {
    const s = parseBrainStatus({ configured: false, state: "nope", repo: "me/notes", error: { kind: "new", message: "x" } });
    expect(s.configured).toBe(false);
    expect(s.state).toBe("error");
    expect(s.conflicts).toEqual([]);
    expect(s.error).toEqual({ kind: "other", message: "x" });
    expect(parseBrainStatus(null).configured).toBe(false);
  });
});

describe("brain words", () => {
  it("names the state, sign-in and repository", () => {
    expect(stateLabel("syncing")).toBe("Syncing…");
    expect(authLabel("token")).toBe("Token kept by HaryX");
    expect(repoLabel("https://github.com/conghai20/second-brain.git")).toBe("conghai20/second-brain");
    expect(repoLabel("me/notes")).toBe("me/notes");
    expect(repoLabel(null)).toBe("");
  });

  it("says when it last synced and what is waiting", () => {
    expect(lastSyncText("2026-12-14T09:12:03Z", NOW)).toBe("2 min ago");
    expect(lastSyncText(null, NOW)).toBe("never");
    expect(lastSyncText("2026-12-14T09:13:50Z", NOW)).toBe("just now");
    expect(lastSyncText("2026-12-13T09:14:03Z", NOW)).toBe("1 day ago");
    expect(lastSyncText("2026-12-11T09:14:03Z", NOW)).toBe("3 days ago");
    expect(aheadBehindText({ ahead: 2, behind: 0 })).toBe("2 to send · 0 to receive");
    expect(aheadBehindText({ ahead: 0, behind: 0 })).toBeNull();
  });

  it("formats the LFS size in decimal units", () => {
    expect(lfsText(52428800)).toBe("52.4 MB in Git LFS");
    expect(lfsText(1_500_000)).toBe("1.5 MB in Git LFS");
    expect(lfsText(0)).toBe("0 bytes in Git LFS");
  });

  it("words the flyout row by state", () => {
    const s = parseBrainStatus(fixture);
    expect(flyoutStateText(s, NOW)).toBe("Conflict in 1 note");
    expect(flyoutStateText({ ...s, state: "synced" }, NOW)).toBe("Synced 2 min ago");
    expect(flyoutStateText({ ...s, state: "paused" }, NOW)).toBe("Paused");
    expect(flyoutStateText({ ...s, state: "error" }, NOW)).toBe("Sync failed");
  });

  it("offers Get Obsidian only when it is not installed", () => {
    expect(obsidianButton("not-installed")).toBe("Get Obsidian");
    expect(obsidianButton("not-registered")).toBe("Open in Obsidian");
  });

  it("picks one fix per error kind", () => {
    expect(errorFix("auth")).toEqual({ kind: "signIn" });
    expect(errorFix("git-missing")).toMatchObject({ url: "https://git-scm.com/downloads" });
    expect(errorFix("lfs-missing")).toMatchObject({ url: "https://git-lfs.com" });
    expect(errorFix("lfs-quota")).toMatchObject({ label: "Manage storage", url: "https://github.com/settings/billing" });
    expect(errorFix("network")).toEqual({ kind: "sync" });
    expect(errorFix("other")).toEqual({ kind: "sync" });
  });

  it("enables Set up only with a folder, and a repository unless one was synced", () => {
    expect(canSetUp("", "me/notes", null)).toBe(false);
    expect(canSetUp("C:\\Vault", "", null)).toBe(false);
    expect(canSetUp("C:\\Vault", "me/notes", null)).toBe(true);
    expect(canSetUp("C:\\Vault", "", "me/notes")).toBe(true);
  });
});
