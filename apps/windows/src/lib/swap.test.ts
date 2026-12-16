import { describe, expect, it } from "vitest";
import feedJson from "../../../../packages/contracts/haryx/accounts-all.json";
import { ADD_ACTIONS, parseAddRoute } from "./addMenu";
import { hasUsage, inUseOf, isUnknownCommand, parseFeed, providerName, shownProviders, tightestWindow } from "./feed";
import { feedStatus } from "./feedCard";
import {
  AUTO_FOOTER,
  REMOVE_MESSAGE,
  SIGN_IN_LINE,
  APP_SIGN_IN,
  appAdd,
  addKeyArgs,
  autoCaption,
  appRunningOf,
  autoArgs,
  parseAuto,
  quitToSwitch,
  runningCliOf,
  runningCliWarning,
  swapDetail,
  swapOffersSignIn,
  switchArgs,
  warningsFor,
  withAuto,
} from "./swap";

const feed = parseFeed(feedJson);
const of = (p: string) => feed.accounts.filter((a) => a.provider === p);

describe("Grok, Copilot and Zed in the feed", () => {
  it("decodes the three providers and their auto-switch", () => {
    const p = (id: string) => feed.providers.find((x) => x.id === id)!;
    expect(p("grok").autoSwitch).toEqual({ on: true, threshold: 95 });
    expect(p("copilot").autoSwitch).toEqual({ on: false, threshold: 95 });
    expect(p("zed").autoSwitch).toBeNull();
    expect(p("zed").supports.autoSwitch).toBe(false);
    expect(providerName("copilot")).toBe("GitHub Copilot");
    expect(shownProviders(feed, [])).toEqual(expect.arrayContaining(["grok", "copilot", "zed"]));
  });

  it("reads Grok's and Copilot's monthly window, and nothing for Zed", () => {
    expect(tightestWindow(inUseOf(of("grok"))!.windows)?.pct).toBe(42);
    expect(tightestWindow(inUseOf(of("copilot"))!.windows)?.label).toBe("Month");
    const zed = inUseOf(of("zed"))!;
    expect(zed.windows).toEqual([]);
    expect(hasUsage("zed")).toBe(false);
    expect(feedStatus(zed, null)?.text).toBe("HaryX reads no usage for Zed.");
  });

  it("says why a Copilot account has no reading, and a Grok key bills per token", () => {
    const hubot = of("copilot").find((a) => a.num === 2)!;
    expect(hubot.signedIn).toBe(false);
    expect(feedStatus(hubot, null)?.text).toBe("Sign-in needed");
    expect(feedStatus(of("grok").find((a) => a.num === 2)!, null)?.text).toMatch(/^API key/);
  });

  it("offers sign-in again for sign-ins, not keys, and names Zed's user id", () => {
    const [home, key] = of("grok");
    expect(swapOffersSignIn(home!)).toBe(true);
    expect(swapOffersSignIn(key!)).toBe(false);
    const [one, work] = of("zed");
    expect(swapDetail(one!)).toBe("User ID");
    expect(swapDetail(work!)).toBe("User ID 5151");
    expect(swapDetail(home!)).toBeNull();
  });

  it("reads Kiro's monthly credits and offers its auto-switch", () => {
    const kiro = feed.providers.find((x) => x.id === "kiro")!;
    expect(kiro.autoSwitch).toEqual({ on: false, threshold: 95 });
    const work = inUseOf(of("kiro"))!;
    expect(work.label).toBe("work");
    expect(tightestWindow(work.windows)?.pct).toBe(61);
    expect(hasUsage("kiro")).toBe(true);
    expect(swapOffersSignIn(work)).toBe(true);
    expect(swapDetail(work)).toBeNull();
  });
});

describe("swap commands", () => {
  it("builds the CLI's words", () => {
    expect(switchArgs("zed", 2)).toEqual(["ai", "--provider", "zed", "switch", "2", "--json"]);
    expect(switchArgs("zed", 2, true)).toEqual(["ai", "--provider", "zed", "switch", "2", "--reopen", "--json"]);
    expect(autoArgs("grok", { on: false })).toEqual(["ai", "--provider", "grok", "auto", "off", "--json"]);
    expect(autoArgs("copilot", { threshold: 90 })).toEqual(["ai", "--provider", "copilot", "auto", "--threshold", "90", "--json"]);
    expect(addKeyArgs(" api ")).toEqual(["ai", "--provider", "grok", "add-key", "-", "--alias", "api", "--json"]);
    expect(addKeyArgs("")).toEqual(["ai", "--provider", "grok", "add-key", "-", "--json"]);
  });

  it("reads the appRunning error and asks to quit", () => {
    const out = JSON.stringify({ schemaVersion: 1, error: { type: "AppRunningError", message: "Zed is running", code: "appRunning", app: "Zed", pids: [42] } });
    expect(appRunningOf(out)).toEqual({ app: "Zed", pids: [42] });
    expect(appRunningOf(JSON.stringify({ error: { message: "nope" } }))).toBeNull();
    expect(appRunningOf("not json")).toBeNull();
    expect(quitToSwitch("Zed")).toEqual({ title: "Quit Zed to switch?", message: "It reopens on the new account.", okLabel: "Quit and Reopen" });
  });

  it("warns about running Copilot sessions only", () => {
    expect(runningCliOf({ runningCli: [1, 2] })).toEqual([1, 2]);
    expect(runningCliOf({})).toEqual([]);
    expect(runningCliWarning("copilot", "work", [1])).toBe("GitHub Copilot sessions already running stay on the old account. Restart them to use work.");
    expect(runningCliWarning("grok", "work", [1])).toBeNull();
    expect(runningCliWarning("copilot", "work", [])).toBeNull();
  });

  it("applies auto's answer to the feed without changing the old one", () => {
    const auto = parseAuto({ schemaVersion: 1, provider: "copilot", autoSwitch: true, threshold: 90 })!;
    const next = withAuto(feed, "copilot", auto);
    expect(next.providers.find((p) => p.id === "copilot")?.autoSwitch).toEqual({ on: true, threshold: 90 });
    expect(feed.providers.find((p) => p.id === "copilot")?.autoSwitch?.on).toBe(false);
    expect(parseAuto({})).toBeNull();
  });

  it("says the same words as the macOS app", () => {
    expect(REMOVE_MESSAGE).toBe("HaryX forgets this account on this PC. The sign-in the tool uses now is left alone, and copies synced to your other machines stay.");
    expect(autoCaption("Grok")).toBe("Moves Grok to the signed-in account with the most left when the one in use reaches the line.");
    expect(AUTO_FOOTER).toBe("Checks every 5 minutes, even with HaryX closed.");
    expect(appAdd("Zed").title).toBe("Sign in in Zed, then come back");
    expect(appAdd("Kiro")).toEqual({
      title: "Sign in in Kiro, then come back",
      message: "HaryX opens Kiro and waits up to 10 minutes for the new sign-in. If Kiro is open, it quits and reopens first.",
      okLabel: "Open Kiro",
    });
    expect(APP_SIGN_IN).toEqual(["zed", "kiro"]);
    expect(SIGN_IN_LINE.copilot).toBe("GitHub Copilot CLI is signing you in. Follow its steps here; your browser opens GitHub.");
  });

  it("keeps doctor warnings per provider", () => {
    const w = [{ provider: "copilot", message: "GH_TOKEN is set" }];
    expect(warningsFor(w, "copilot")).toEqual(["GH_TOKEN is set"]);
    expect(warningsFor(w, "grok")).toEqual([]);
    expect(warningsFor(undefined, "copilot")).toEqual([]);
  });

  it("adds through the provider's own sign-in, and Grok's key dialog by route", () => {
    expect(ADD_ACTIONS.grok?.map((e) => e.label)).toEqual(["Sign In to Grok…", "Add xAI API Key…"]);
    expect(ADD_ACTIONS.copilot?.map((e) => e.label)).toEqual(["Sign In to GitHub Copilot…"]);
    expect(ADD_ACTIONS.zed?.map((e) => e.label)).toEqual(["Sign In to Zed…"]);
    expect(ADD_ACTIONS.kiro?.map((e) => e.label)).toEqual(["Sign In to Kiro…"]);
    expect(parseAddRoute("add-grok-key")).toBe("grok-key");
  });

  it("falls back to the bundled haryx when an older one does not know a provider", () => {
    expect(isUnknownCommand("error: invalid value 'grok' for '--only <ONLY>'")).toBe(true);
    // Any other invalid value is a real error, never hidden behind the bundled haryx.
    expect(isUnknownCommand("error: invalid value '200' for '--threshold <N>'")).toBe(false);
    expect(isUnknownCommand("Codex: invalid value in auth.json")).toBe(false);
  });
});
