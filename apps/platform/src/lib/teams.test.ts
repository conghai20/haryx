import { describe, expect, it, vi } from "vitest";
import { createApi, ApiError } from "./api";
import { checkFingerprint, createTeamsApi, fingerprint, inviteRequest, isJoinPath, parseJoinLink, teamErrorMessage, INVITE_DAY_PRESETS, INVITE_DAYS, INVITE_USE_PRESETS, INVITE_USES } from "./teams";
import show from "../../../../packages/contracts/haryx/team-show.json";

const reply = (status: number, body?: unknown) => new Response(body === undefined ? null : JSON.stringify(body), { status });

function make(res: Response = reply(204)) {
  const fetch = vi.fn(async () => res.clone());
  const request = createApi({ getToken: async () => "tok", fetch: fetch as unknown as typeof globalThis.fetch });
  const call = (i = 0) => {
    const [url, init] = fetch.mock.calls[i] as unknown as [string, RequestInit];
    return { url, method: init.method ?? "GET", body: init.body ? JSON.parse(init.body as string) : undefined };
  };
  return { teams: createTeamsApi(request), call };
}

const T = "7b1e2c44-9d0a-4f61-8c3e-2a5b6d7e8f90";
const U = "0d5e8f8e-1111-4c2b-8a57-0b7d1d6f9e22";

describe("team endpoints", () => {
  it.each([
    ["list", (t: ReturnType<typeof createTeamsApi>) => t.list(), "GET", "/api/v1/teams", undefined],
    ["create", (t: ReturnType<typeof createTeamsApi>) => t.create("Studio", "Hai"), "POST", "/api/v1/teams", { name: "Studio", label: "Hai" }],
    ["get", (t: ReturnType<typeof createTeamsApi>) => t.get(T), "GET", `/api/v1/teams/${T}`, undefined],
    ["rename", (t: ReturnType<typeof createTeamsApi>) => t.rename(T, "Ops"), "PATCH", `/api/v1/teams/${T}`, { name: "Ops" }],
    ["delete", (t: ReturnType<typeof createTeamsApi>) => t.remove(T), "DELETE", `/api/v1/teams/${T}`, undefined],
    ["invite", (t: ReturnType<typeof createTeamsApi>) => t.invite(T, { email: "an@example.com", expiresInDays: 7, maxUses: 1 }), "POST", `/api/v1/teams/${T}/invites`, { email: "an@example.com", expiresInDays: 7, maxUses: 1 }],
    ["revoke", (t: ReturnType<typeof createTeamsApi>) => t.revokeInvite(T, "inv"), "DELETE", `/api/v1/teams/${T}/invites/inv`, undefined],
    ["join by code", (t: ReturnType<typeof createTeamsApi>) => t.join({ code: "AbC-123" }, "Minh"), "POST", "/api/v1/teams/join", { code: "AbC-123", label: "Minh" }],
    ["join by invite", (t: ReturnType<typeof createTeamsApi>) => t.join({ inviteId: U }, "Minh"), "POST", "/api/v1/teams/join", { inviteId: U, label: "Minh" }],
    ["approve", (t: ReturnType<typeof createTeamsApi>) => t.approve(T, U), "POST", `/api/v1/teams/${T}/members/${U}/approve`, undefined],
    ["role", (t: ReturnType<typeof createTeamsApi>) => t.setRole(T, U, "admin"), "PATCH", `/api/v1/teams/${T}/members/${U}`, { role: "admin" }],
    ["remove/leave", (t: ReturnType<typeof createTeamsApi>) => t.removeMember(T, U), "DELETE", `/api/v1/teams/${T}/members/${U}`, undefined],
  ])("%s calls %s %s", async (_n, run, method, url, body) => {
    const { teams, call } = make();
    await run(teams);
    expect(call()).toEqual({ url, method, body });
  });

  it("escapes path segments", async () => {
    const { teams, call } = make();
    await teams.get("a/b?c");
    expect(call().url).toBe("/api/v1/teams/a%2Fb%3Fc");
  });

  it("parses the team list", async () => {
    const body = { teams: [{ teamId: T, name: "Studio", role: "admin", status: "active", epoch: 2, memberCount: 3 }], invites: [] };
    const { teams } = make(reply(200, body));
    expect(await teams.list()).toEqual(body);
  });

  it("surfaces no_recipient as its code", async () => {
    const { teams } = make(reply(409, { error: "no_recipient" }));
    const err = (await teams.join({ code: "abcd" }, "Minh").catch((e: unknown) => e)) as ApiError;
    expect(err).toBeInstanceOf(ApiError);
    expect(err.code).toBe("no_recipient");
    expect(teamErrorMessage(err)).toMatch(/sync/i);
  });
});

describe("fingerprint", () => {
  const first = show.members[0]!;
  const hai = first.recipient;
  it("is the first 16 hex of SHA-256 over the recipient, in groups of four", async () => {
    // printf %s <recipient> | shasum -a 256 | cut -c1-16
    expect(await fingerprint(hai)).toBe("cf7e 5682 3131 5068");
  });
  it("matches a claim that agrees, ignoring case and spacing", async () => {
    expect(await checkFingerprint({ recipient: hai, fingerprint: "CF7E5682 31315068" })).toEqual({ state: "ok", value: "cf7e 5682 3131 5068" });
  });
  it("flags a claim that disagrees", async () => {
    expect(await checkFingerprint({ recipient: hai, fingerprint: "3f0c 6a52 6a3e 4d2b" })).toEqual({ state: "mismatch", value: "cf7e 5682 3131 5068", claimed: "3f0c 6a52 6a3e 4d2b" });
  });
  it("agrees with the fixture's fingerprints", async () => {
    for (const m of show.members) expect((await checkFingerprint(m)).state).toBe("ok");
  });
  it("reports a member with no recipient", async () => {
    expect(await checkFingerprint({ recipient: null, fingerprint: null })).toEqual({ state: "missing" });
  });
});

describe("join links", () => {
  it.each([
    ["/platform/join/AbC-123", "", { code: "AbC-123" }],
    ["/platform/join/AbC-123/", "", { code: "AbC-123" }],
    ["/platform/join", `?invite=${U}`, { inviteId: U }],
    ["/platform/join/", `?invite=${U.toUpperCase()}`, { inviteId: U }],
    ["/platform/", `?invite=${U}`, { inviteId: U }],
    ["/platform/join", "?invite=not-a-uuid", null],
    ["/platform/join/bad%20code", "", null],
    ["/platform/join/%E0%A4%A", "", null],
    ["/platform/join/a/b", "", null],
    ["/platform/join", "", null],
    ["/platform/", "", null],
    ["/elsewhere/join/AbC-123", "", null],
  ])("%s%s", (path, search, want) => {
    expect(parseJoinLink(path, search)).toEqual(want);
  });
  it("honours another base", () => {
    expect(parseJoinLink("/join/abcd", "", "/")).toEqual({ code: "abcd" });
  });
  it("knows the landing path even when the code is bad", () => {
    expect(isJoinPath("/platform/join/!!")).toBe(true);
    expect(isJoinPath("/platform/")).toBe(false);
  });
});

describe("invite form", () => {
  it("an email invite has one use", () => {
    expect(inviteRequest({ email: " an@example.com ", days: 7, uses: 10 })).toEqual({ ok: true, body: { email: "an@example.com", expiresInDays: 7, maxUses: 1 } });
  });
  it("a link invite keeps its uses", () => {
    expect(inviteRequest({ email: "", days: 3, uses: 5 })).toEqual({ ok: true, body: { expiresInDays: 3, maxUses: 5 } });
  });
  it.each([
    [{ email: "nope", days: 7, uses: 1 }],
    [{ email: "", days: 0, uses: 1 }],
    [{ email: "", days: 31, uses: 1 }],
    [{ email: "", days: 7, uses: 51 }],
    [{ email: "", days: Number.NaN, uses: 1 }],
  ])("rejects %o", (form) => {
    expect(inviteRequest(form).ok).toBe(false);
  });
});

describe("invite presets", () => {
  it("stay inside the server's ranges and include the defaults", () => {
    for (const d of INVITE_DAY_PRESETS) expect(d >= INVITE_DAYS.min && d <= INVITE_DAYS.max).toBe(true);
    for (const u of INVITE_USE_PRESETS) expect(u >= INVITE_USES.min && u <= INVITE_USES.max).toBe(true);
    expect(INVITE_DAY_PRESETS).toContain(INVITE_DAYS.fallback);
    expect(INVITE_USE_PRESETS).toContain(INVITE_USES.fallback);
  });
});
