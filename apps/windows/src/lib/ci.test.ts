import { describe, expect, it } from "vitest";
import ciStatus from "../../../../packages/contracts/haryx/ci-status.json";
import ciSync from "../../../../packages/contracts/haryx/ci-sync.json";
import {
  accountGroups,
  ciFailure,
  defaultSecret,
  firstFailure,
  followText,
  headroomText,
  parseCiStatus,
  parseCiSync,
  placeText,
  forgeName,
  idForge,
  removedText,
  targetText,
  syncSummary,
  tokenAccounts,
} from "./ci";

describe("parseCiStatus", () => {
  it("reads the ci-status contract", () => {
    const status = parseCiStatus(ciStatus);
    expect(status).not.toBeNull();
    expect(status!.targets).toHaveLength(2);
    const [app, site] = status!.targets;
    expect(app).toMatchObject({
      id: "acme/app:CLAUDE_CODE_OAUTH_TOKEN",
      repo: "acme/app",
      environment: null,
      secret: "CLAUDE_CODE_OAUTH_TOKEN",
      account: null,
      group: null,
      pushedAccount: "b@example.com",
      lastError: null,
    });
    expect(app!.forge).toBe("github");
    expect(site).toMatchObject({ forge: "gitlab", repo: "acme/web/site" });
    expect(site).toMatchObject({ environment: "prod", account: "api-key-3@token.local", lastError: "HTTP 404: Not Found" });
    expect(status!.accounts.map((a) => [a.number, a.credential, a.headroom])).toEqual([
      ["1", "setup_token", 3],
      ["2", "setup_token", 90],
      ["3", "api_key", null],
    ]);
    expect(status!.accounts[0]!.groups).toEqual(["ci"]);
  });

  it("never carries a token field", () => {
    expect(JSON.stringify(parseCiStatus(ciStatus))).not.toMatch(/token"\s*:|sk-ant/);
  });

  it("refuses something that is not a status and skips rows it can't read", () => {
    expect(parseCiStatus({ ok: false })).toBeNull();
    expect(parseCiStatus(null)).toBeNull();
    const status = parseCiStatus({ targets: [{ id: "x" }, { id: "a/b:S", repo: "a/b" }], accounts: [{ number: "1" }] });
    expect(status!.targets.map((t) => t.id)).toEqual(["a/b:S"]);
    expect(status!.accounts).toEqual([]);
  });
});

describe("parseCiSync", () => {
  it("reads the ci-sync contract", () => {
    const sync = parseCiSync(ciSync)!;
    expect(sync.results).toEqual([
      { target: "acme/app:CLAUDE_CODE_OAUTH_TOKEN", result: "pushed", account: "b@example.com", previous: "a@example.com", error: null },
      {
        target: "gitlab:acme/web/site@prod:ANTHROPIC_API_KEY",
        result: "failed",
        account: "api-key-3@token.local",
        previous: null,
        error: "HTTP 404: Not Found",
      },
    ]);
    expect(sync.added).toBeNull();
  });

  it("reads add's answer, and an empty sync", () => {
    expect(parseCiSync({ ...ciSync, added: "acme/app:CLAUDE_CODE_OAUTH_TOKEN" })!.added).toBe("acme/app:CLAUDE_CODE_OAUTH_TOKEN");
    expect(parseCiSync({ results: [] })).toEqual({ results: [], added: null });
    expect(parseCiSync({ removed: "x" })).toBeNull();
  });
});

describe("words", () => {
  const status = parseCiStatus(ciStatus)!;

  it("says what a target follows and where it lives", () => {
    expect(followText({ account: null, group: null })).toBe("Most quota left");
    expect(followText({ account: null, group: "ci" })).toBe("Group ci");
    expect(followText({ account: "a@example.com", group: null })).toBe("Pinned to a@example.com");
    expect(placeText(status.targets[0]!)).toBe("acme/app");
    expect(placeText(status.targets[1]!)).toBe("GitLab acme/web/site, environment scope prod");
  });

  it("lists enabled token accounts, their groups and their headroom", () => {
    const accounts = tokenAccounts({ ...status, accounts: [...status.accounts, { ...status.accounts[0]!, email: "off@x", disabled: true }] });
    expect(accounts.map((a) => a.email)).toEqual(["a@example.com", "b@example.com", "api-key-3@token.local"]);
    expect(accountGroups(accounts)).toEqual(["ci"]);
    expect(accounts.map(headroomText)).toEqual(["3% left", "90% left", "API key"]);
  });

  it("names the default secret by credential", () => {
    expect(defaultSecret(null)).toBe("CLAUDE_CODE_OAUTH_TOKEN");
    expect(defaultSecret(status.accounts[2]!)).toBe("ANTHROPIC_API_KEY");
  });

  it("sums a sync up and finds its first failure", () => {
    const sync = parseCiSync(ciSync)!;
    expect(syncSummary(sync)).toBe("1 pushed, 1 failed");
    expect(syncSummary({ results: [], added: null })).toBe("No targets to sync");
    expect(firstFailure(sync)).toBe("GitLab acme/web/site@prod:ANTHROPIC_API_KEY: HTTP 404: Not Found");
  });

  it("reads the backend's failure envelope", () => {
    expect(ciFailure({ ok: false, code: "invalid", message: "Enter the repository as OWNER/REPO." })).toEqual({
      ok: false,
      code: "invalid",
      message: "Enter the repository as OWNER/REPO.",
    });
    expect(ciFailure(ciSync)).toBeNull();
  });
});

describe("forge", () => {
  const target = (extra: Record<string, unknown>) => parseCiStatus({ targets: [{ repo: "acme/app", ...extra }] })!.targets[0]!;

  it("reads the forge, and falls back to the id when an older CLI prints none", () => {
    expect(target({ id: "acme/app:K", forge: "gitlab" }).forge).toBe("gitlab");
    expect(target({ id: "acme/app:K" }).forge).toBe("github");
    expect(target({ id: "gitlab:acme/app:K" }).forge).toBe("gitlab");
    expect(target({ id: "acme/app:K", forge: "bitbucket" }).forge).toBe("github");
    expect(idForge("gitlab:acme/backend/api@review/*:KEY")).toBe("gitlab");
    expect(idForge("acme/app@prod:KEY")).toBe("github");
    expect(targetText("gitlab:acme/backend/api@review/*:KEY")).toBe("GitLab acme/backend/api@review/*:KEY");
    expect(targetText("acme/app@prod:KEY")).toBe("acme/app@prod:KEY");
  });

  it("names each forge", () => {
    expect(forgeName("github")).toBe("GitHub");
    expect(forgeName("gitlab")).toBe("GitLab");
  });

  it("labels a GitLab target with its project and environment scope", () => {
    expect(placeText({ forge: "gitlab", repo: "acme/backend/api", environment: "review/*" })).toBe(
      "GitLab acme/backend/api, environment scope review/*",
    );
    expect(placeText({ forge: "gitlab", repo: "acme/backend/api", environment: null })).toBe("GitLab acme/backend/api");
    expect(placeText({ forge: "github", repo: "acme/site", environment: "prod" })).toBe("acme/site · prod");
  });

  it("says where a removed secret is", () => {
    expect(removedText({ forge: "gitlab", repo: "acme/web/site" }, true)).toBe("Removed acme/web/site and deleted its secret on GitLab");
    expect(removedText({ forge: "github", repo: "acme/app" }, false)).toBe("Removed acme/app; the secret stays on GitHub");
  });
});
