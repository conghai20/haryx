import { describe, expect, it } from "vitest";
import fixture from "../../../../packages/contracts/haryx/brain-status.json";
import authList from "../../../../packages/contracts/haryx/brain-auth-list.json";
import reposFixture from "../../../../packages/contracts/haryx/brain-repos.json";
import {
  allSkippedFiles,
  aheadBehindText,
  agentsCaption,
  agentsTitle,
  authLabel,
  conflictTitle,
  errorFix,
  errorHeadline,
  failedCaption,
  flyoutStateText,
  heldFor,
  lastSyncText,
  lfsText,
  obsidianButton,
  parseBrainStatus,
  parseRepos,
  parseSignIns,
  repoLabel,
  repoShapeOk,
  repoUrl,
  schedulePhrase,
  scheduleLine,
  setupMissing,
  setupSteps,
  signInLabel,
  signInProblem,
  skippedName,
  skippedReason,
  skippedText,
  stateLabel,
  syncPhrase,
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
  const base = parseBrainStatus(fixture);
  const at = (msAgo: number) => new Date(NOW - msAgo).toISOString();

  it("names the state, sign-in and repository", () => {
    expect(stateLabel("syncing")).toBe("Syncing");
    expect(stateLabel("not-configured")).toBe("Not set up");
    expect(authLabel("wecoap")).toBe("WeCoAp GitHub link");
    expect(authLabel("gh")).toBe("GitHub CLI (gh)");
    expect(authLabel("token")).toBe("Token kept by HaryX");
    expect(authLabel("none")).toBe("Not signed in");
    expect(repoLabel("https://github.com/conghai20/second-brain.git")).toBe("conghai20/second-brain");
    expect(repoUrl("https://github.com/conghai20/second-brain.git")).toBe("https://github.com/conghai20/second-brain");
    expect(repoUrl("https://gitlab.com/a/b.git")).toBeNull();
    expect(repoUrl("https://github.com/a/b c")).toBeNull();
  });

  it("reads the header: last sync, next sync, what waits", () => {
    const synced = { ...base, state: "synced" as const, conflicts: [], lastSyncAt: at(30_000) };
    expect(syncPhrase(synced, NOW)).toBe("Last sync just now");
    expect(syncPhrase({ ...synced, lastSyncAt: null }, NOW)).toBe("Not synced yet");
    expect(syncPhrase({ ...base, lastSyncAt: at(120_000) }, NOW)).toBe("Last sync 2 min ago");
    expect(schedulePhrase({ ...synced, state: "error", schedule: "on" }, NOW)).toBe("Retrying every 2 minutes");
    expect(schedulePhrase(synced, NOW)).toBe("Next sync in about 2 min");
    expect(schedulePhrase({ ...synced, lastSyncAt: at(80_000) }, NOW)).toBe("Next sync in under a minute");
    expect(schedulePhrase({ ...synced, lastSyncAt: at(5 * 60_000) }, NOW)).toBe("Next sync any moment");
    expect(schedulePhrase({ ...synced, schedule: "off" }, NOW)).toBe("Background sync off");
    expect(schedulePhrase({ ...synced, state: "paused" }, NOW)).toBe("Nothing syncs while paused");
    expect(scheduleLine({ ...synced, ahead: 2, behind: 0 }, NOW)).toBe("Next sync in about 2 min · 2 to send · 0 to receive");
    expect(aheadBehindText({ ahead: 0, behind: 0 })).toBeNull();
    expect(scheduleLine({ ...synced, ahead: 0, behind: 0, lastSyncAt: at(80_000) }, NOW)).toBe(
      "Next sync in under a minute · Up to date",
    );
    expect(scheduleLine({ ...synced, ahead: 0, behind: 0, state: "paused", schedule: "on" }, NOW)).toBe("Nothing syncs while paused");
  });

  it("says how long pushes have been held", () => {
    expect(heldFor(at(30_000), NOW)).toBe("under a minute");
    expect(heldFor(at(34 * 60_000), NOW)).toBe("34 min");
    expect(heldFor(at(3 * 3_600_000), NOW)).toBe("3 hr");
    expect(heldFor(at(86_400_000), NOW)).toBe("1 day");
    expect(heldFor(at(4 * 86_400_000), NOW)).toBe("4 days");
    expect(conflictTitle({ conflicts: ["a.md", "b.md"], conflictSince: at(34 * 60_000) }, NOW)).toBe(
      "Conflict in 2 notes · pushes held for 34 min",
    );
    expect(conflictTitle({ conflicts: ["a.md"], conflictSince: null }, NOW)).toBe("Conflict in 1 note");
  });

  it("gives errors a plain headline and counts a streak", () => {
    expect(errorHeadline("auth")).toBe("GitHub refused the sign-in");
    expect(errorHeadline("lfs-quota")).toBe("Git LFS storage is full");
    expect(errorHeadline("git-missing")).toBe("Git isn't installed");
    expect(errorHeadline("lfs-missing")).toBe("Git LFS isn't installed");
    expect(errorHeadline("network")).toBe("Couldn't reach GitHub");
    expect(errorHeadline("other")).toBe("The last sync failed");
    expect(failedCaption(1)).toBeNull();
    expect(failedCaption(3)).toBe("Failed 3 times in a row.");
    expect(errorFix("lfs-quota")).toEqual({ kind: "link", label: "Manage storage", url: "https://github.com/settings/billing" });
    expect(errorFix("auth")).toEqual({ kind: "signIn" });
    expect(errorFix("network")).toEqual({ kind: "sync" });
  });

  it("formats the attachments size", () => {
    expect(lfsText(0)).toBe("None yet");
    expect(lfsText(5_000)).toBe("Under 0.1 MB in Git LFS");
    expect(lfsText(52_428_800)).toBe("52.4 MB in Git LFS");
  });

  it("names linked and skipped agents", () => {
    expect(agentsCaption([])).toBe("Tells your AI agents where the vault is and how to write to it.");
    expect(agentsCaption(["claude-code", "codex"])).toBe("Claude Code, Codex");
    expect(agentsCaption(["claude-code", "codex", "gemini-cli", "cursor", "opencode"])).toBe(
      "Claude Code, Codex, Gemini CLI and 2 more",
    );
    expect(agentsTitle(["claude-code", "codex"])).toBe("Claude Code, Codex");
    expect(skippedText({ agent: "cursor", reason: "cannot write" })).toBe("Cursor skipped: cannot write");
    expect(skippedText({ agent: "zed", reason: "r" })).toBe("zed skipped: r");
  });

  it("words the flyout row and the Obsidian button", () => {
    expect(flyoutStateText(base, NOW)).toBe("Conflict in 1 note · pushes held");
    expect(flyoutStateText({ ...base, state: "error", conflicts: [] }, NOW)).toBe("Sync failed");
    expect(obsidianButton("not-installed")).toBe("Get Obsidian");
    expect(obsidianButton("registered")).toBe("Open in Obsidian");
    expect(lastSyncText(null, NOW)).toBe("never");
  });

  it("checks the repository's shape as it is typed", () => {
    expect(repoShapeOk("you/second-brain")).toBe(true);
    expect(repoShapeOk("https://github.com/you/second-brain.git")).toBe(true);
    expect(repoShapeOk("second-brain")).toBe(false);
    expect(repoShapeOk("a/b/c")).toBe(false);
    expect(repoShapeOk("a /b")).toBe(false);
    expect(repoShapeOk("https://")).toBe(false);
    expect(setupMissing(setupSteps("gh", null, "second-brain", "/v"))).toBe("Enter the repository.");
  });

  it("orders setup: sign-in, repository, folder", () => {
    const none = setupSteps("none", null, "", "");
    expect(setupMissing(none)).toBe("Sign in to GitHub first.");
    expect(setupMissing(setupSteps("gh", null, "  ", ""))).toBe("Enter the repository.");
    expect(setupMissing(setupSteps("gh", null, "a/b", ""))).toBe("Choose a folder.");
    expect(setupMissing(setupSteps("token", "https://github.com/a/b.git", "", "/v"))).toBeNull();
  });
});


describe("choosing the GitHub sign-in and repository", () => {
  it("reads the sign-in list contract", () => {
    const list = parseSignIns(authList);
    expect(list.chosen).toBe("auto");
    expect(list.ways.map((w) => w.way)).toEqual(["wecoap", "gh", "token"]);
    expect(list.ways.filter((w) => w.available).map((w) => w.way)).toEqual(["gh", "token"]);
    expect(signInLabel(list.ways[1]!)).toBe("GitHub CLI (gh) · octocat");
    expect(signInLabel(list.ways[2]!)).toBe("Token kept by HaryX");
    expect(signInProblem(list, "token")).toBe("GitHub refused this sign-in");
    expect(signInProblem(list, "gh")).toBeNull();
  });

  it("drops unknown ways and malformed repositories", () => {
    expect(parseSignIns({ chosen: "sso", ways: [{ way: "sso", available: true }] })).toEqual({ chosen: "auto", ways: [] });
    expect(parseRepos({ repos: [{ name: "a/b" }, "x", { name: "c/d", url: "https://github.com/c/d.git" }] })).toEqual([
      { name: "c/d", url: "https://github.com/c/d.git" },
    ]);
  });

  it("reads the repositories contract", () => {
    expect(parseRepos(reposFixture).map((r) => r.name)).toEqual(["octocat/second-brain", "octo-org/team-notes"]);
  });
});

import { SERVICE, connectionLine, pullOnlyLine, runnerStale } from "./brainConnections";

describe("connections", () => {
  const s = parseBrainStatus(fixture);
  const now = Date.parse("2026-12-14T09:14:03Z");

  it("reads them from the contract, same words as macOS", () => {
    const n = s.connections.notion;
    expect(n.connected && n.runsHere && n.hasToken).toBe(true);
    expect(connectionLine(n, "notion", now)).toBe("Synced 2 min ago · 412 notes");
    expect(pullOnlyLine(n)).toBe("1 note is only copied from Notion (it holds content Markdown cannot).");
  });

  it("reads an older CLI without them as not connected", () => {
    const old = parseBrainStatus({ ...fixture, connections: undefined });
    expect(old.connections.notion.connected).toBe(false);
    expect(old.connections.notion.state).toBe("off");
  });

  it("offers to take over from a runner quiet for a day", () => {
    const away = { ...s.connections.notion, runsHere: false, machine: "pc", state: "waiting", lastSyncAt: "2026-12-13T08:00:00Z", pages: 3 };
    expect(runnerStale(away, now)).toBe(true);
    expect(runnerStale(s.connections.notion, now)).toBe(false);
    expect(connectionLine(away, "notion", now)).toBe("Runs on pc · 3 notes");
  });

  it("says Disconnect stops Notion everywhere", () => {
    expect(SERVICE.notion.disconnectMessage).toContain("all your machines");
  });
});

describe("skipped files", () => {
  it("lists the vault's then Notion's, with size and reason", () => {
    const files = allSkippedFiles(parseBrainStatus(fixture));
    expect(files.map((f) => f.reason)).toEqual(["too-large", "notion-link"]);
    expect(skippedName(files[0]!)).toBe("raw/interview.bin (150.0 MB)");
    expect(skippedName(files[1]!)).toBe("attachments/notion/Recording.mp4");
    expect(skippedReason("too-large")).toMatch(/^Over GitHub's 100 MB limit/);
    expect(skippedReason("something-new")).toBe("Left out of the sync.");
  });

  it("reads as none from an older CLI", () => {
    const old = parseBrainStatus({ ...fixture, skippedFiles: undefined, connections: undefined });
    expect(allSkippedFiles(old)).toEqual([]);
  });
});
