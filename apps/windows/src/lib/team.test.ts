import { describe, expect, it } from "vitest";
import teamList from "../../../../packages/contracts/haryx/team-list.json";
import teamShow from "../../../../packages/contracts/haryx/team-show.json";
import {
  adminTeams,
  checkFingerprint,
  fingerprintOf,
  holderNames,
  findMe,
  isLastAdmin,
  shareCandidates,
  sharesHeldBy,
  isSetupToken,
  isShareable,
  isShared,
  parseInviteCreated,
  parseJoinResult,
  parseShared,
  parseTeamDetail,
  parseTeamList,
  removeRotateMessage,
  SHARE_TERMS_MESSAGE,
  sharedBadge,
  teamErrorMessage,
  teamFailure,
} from "./team";
import type { Account } from "./types";

const account = (over: Partial<Account>): Account => ({
  number: 1,
  email: "a@example.com",
  active: false,
  usageStatus: "ok",
  ...over,
});

describe("team list", () => {
  it("reads the fixture", () => {
    const list = parseTeamList(teamList);
    expect(list.fingerprint).toBe("cf7e 5682 3131 5068");
    expect(list.teams).toEqual([
      { teamId: "7b1e2c44-9d0a-4f61-8c3e-2a5b6d7e8f90", name: "Studio", role: "admin", status: "active", epoch: 2, memberCount: 3 },
    ]);
    expect(list.invites[0]).toMatchObject({ teamName: "Ops", invitedBy: "Lan", expiresAt: "2026-12-10T08:00:00Z" });
    expect(adminTeams(list).map((t) => t.name)).toEqual(["Studio"]);
  });

  it("drops teams it can't name and survives missing fields", () => {
    const list = parseTeamList({ teams: [{ name: "No id" }, { teamId: "t", name: "T", status: "pending" }] });
    expect(list.fingerprint).toBeNull();
    expect(list.invites).toEqual([]);
    expect(list.teams).toEqual([{ teamId: "t", name: "T", role: "member", status: "pending", epoch: 0, memberCount: 0 }]);
    expect(adminTeams(list)).toEqual([]);
    expect(parseTeamList(null).teams).toEqual([]);
  });
});

describe("team show", () => {
  const team = parseTeamDetail(teamShow)!;

  it("reads members, invites and shares", () => {
    expect(team.name).toBe("Studio");
    expect(team.role).toBe("admin");
    expect(team.members.map((m) => [m.label, m.role, m.status, m.hasKey])).toEqual([
      ["Hai", "admin", "active", true],
      ["Minh", "member", "pending", false],
    ]);
    expect(team.invites).toEqual([
      { inviteId: "5e6f7a8b-9c0d-4e1f-a2b3-c4d5e6f7a8b9", email: "an@example.com", expiresAt: "2026-12-10T08:00:00Z", maxUses: 1, uses: 0 },
    ]);
    expect(team.shares[0]!).toMatchObject({ email: "team@example.com", kind: "setup-token", scope: "all" });
  });

  it("names a share's holders", () => {
    expect(holderNames(team, team.shares[0]!)).toBe("Everyone");
    const chosen = { ...team.shares[0]!, scope: "members" as const, members: [team.members[1]!.userId] };
    expect(holderNames(team, chosen)).toBe("Minh");
    expect(holderNames(team, { ...chosen, members: [] })).toBe("No one");
  });

  it("finds you by myUserId, else by fingerprint", () => {
    expect(team.myUserId).toBe("3f0c6a52-6a3e-4d2b-9a57-0b7d1d6f9e21");
    expect(findMe(team, null)?.label).toBe("Hai");
    expect(findMe({ ...team, myUserId: null }, "CF7E5682 3131 5068")?.label).toBe("Hai");
    expect(findMe({ ...team, myUserId: null }, null)).toBeNull();
  });

  it("offers active members other than you as share targets", () => {
    expect(shareCandidates(team)).toEqual([]);
    const active = { ...team, members: team.members.map((m) => ({ ...m, status: "active" as const })) };
    expect(shareCandidates(active).map((m) => m.label)).toEqual(["Minh"]);
  });

  it("knows which shares reached a member", () => {
    expect(sharesHeldBy(team, team.members[0]!.userId)).toHaveLength(1);
    expect(sharesHeldBy(team, team.members[1]!.userId)).toHaveLength(0);
  });

  it("knows the last admin", () => {
    expect(isLastAdmin(team, team.members[0]!.userId)).toBe(true);
    expect(isLastAdmin(team, team.members[1]!.userId)).toBe(false);
  });

  it("is null without a team id", () => {
    expect(parseTeamDetail({ name: "x" })).toBeNull();
  });
});

describe("answers", () => {
  it("reads invite and join answers", () => {
    const invite = parseInviteCreated({ inviteId: "i", code: "AB12", link: "https://haryx.wecoap.com/platform/join/AB12", emailed: false });
    expect(invite).toMatchObject({ code: "AB12", emailed: false, email: null });
    expect(parseJoinResult({ teamId: "t", name: "Studio", status: "pending" })).toEqual({ teamId: "t", name: "Studio", status: "pending" });
  });

  it("finds failures", () => {
    expect(teamFailure({ ok: false, code: "sync_locked", message: "locked" })).toEqual({ ok: false, code: "sync_locked", message: "locked" });
    expect(teamFailure({ ok: true })).toBeNull();
    expect(teamFailure(teamList)).toBeNull();
  });
});

describe("shared accounts", () => {
  const shared = { teamId: "t", teamName: "Studio", sharedBy: "Hai" };

  it("reads `shared` from list --json", () => {
    expect(parseShared(null)).toBeNull();
    expect(parseShared(undefined)).toBeNull();
    expect(parseShared({ teamId: "t" })).toBeNull();
    expect(parseShared(shared)).toEqual(shared);
    expect(sharedBadge(shared)).toBe("Shared by Hai · Studio");
  });

  it("offers Share only on your own token accounts", () => {
    expect(isShareable(account({ credential: "setup_token" }))).toBe(true);
    expect(isShareable(account({ credential: "api_key" }))).toBe(true);
    expect(isShareable(account({ usageStatus: "api_key" }))).toBe(true);
    expect(isShareable(account({}))).toBe(false);
    expect(isShareable(account({ credential: "setup_token", shared }))).toBe(false);
    expect(isShared(account({ shared }))).toBe(true);
    expect(isShared(account({ shared: null }))).toBe(false);
    expect(isSetupToken(account({ credential: "setup_token" }))).toBe(true);
    expect(isSetupToken(account({ credential: "api_key" }))).toBe(false);
  });
});

describe("fingerprints", () => {
  const recipient = "age1ql3z7hjy54pw3hyww5ayyfg7zqgvc7w3j2elw8zmrj2kg5sfn9aqmcac8p";

  it("are the first 16 hex of SHA-256, in groups of four", async () => {
    // The macOS app's test pins the same value.
    expect(await fingerprintOf(recipient)).toBe("cf7e 5682 3131 5068");
  });

  it("flag a stored value that doesn't match the recipient", async () => {
    const m = parseTeamDetail(teamShow)!.members[0]!;
    expect(await checkFingerprint({ ...m, recipient, fingerprint: "CF7E 5682 3131 5068" })).toEqual({ shown: "cf7e 5682 3131 5068", matches: true });
    expect(await checkFingerprint({ ...m, recipient, fingerprint: "0000 0000 0000 0000" })).toEqual({ shown: "cf7e 5682 3131 5068", matches: false });
    expect(await checkFingerprint({ ...m, recipient: null, fingerprint: "abcd" })).toEqual({ shown: "abcd", matches: true });
  });
});

describe("words", () => {
  it("turns codes into plain messages", () => {
    expect(teamErrorMessage({ code: "sync_locked", message: "x" })).toBe("Unlock sync first");
    expect(teamErrorMessage({ code: "not_admin", message: "x" })).toBe("Only a team admin can do that.");
    expect(teamErrorMessage({ code: "invite_invalid", message: "x" })).toMatch(/expired/);
    expect(teamErrorMessage({ code: "something_new", message: "The CLI's words" })).toBe("The CLI's words");
  });

  it("warns about the terms and the copied token", () => {
    expect(SHARE_TERMS_MESSAGE).toMatch(/Consumer Terms/);
    expect(SHARE_TERMS_MESSAGE).toMatch(/suspended/);
    expect(SHARE_TERMS_MESSAGE).toMatch(/risk is yours/);
    expect(removeRotateMessage("Minh")).toMatch(/Minh .*copied a token/);
  });
});

describe("fixture fingerprints", () => {
  it("match each member's recipient", async () => {
    const team = parseTeamDetail(teamShow)!;
    for (const m of team.members) expect((await checkFingerprint(m)).matches).toBe(true);
    expect((await checkFingerprint(team.members[1]!)).shown).toBe("6a80 4773 9828 40fa");
  });
});
