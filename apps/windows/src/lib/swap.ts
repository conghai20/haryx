// Grok, GitHub Copilot, Zed and Kiro: the providers HaryX switches through `haryx ai --provider <id> …`
// (contract: packages/contracts/haryx/accounts-<id>.json). Their words and the shapes the CLI prints,
// pure so the tests read them; swap.svelte.ts runs the commands.

import type { Feed, FeedAccount } from "./feed";
import type { ThresholdRule } from "./threshold";

export const SWAP_PROVIDERS = ["grok", "copilot", "zed", "kiro"] as const;
export type SwapProvider = (typeof SWAP_PROVIDERS)[number];

/** The ones with auto-switch (`auto [on|off] [--threshold N]`); Zed has no usage to switch on. */
export const AUTO_SWAP_PROVIDERS: readonly SwapProvider[] = ["grok", "copilot", "kiro"];

/** The ones that sign in inside their own app, which HaryX quits and reopens around a change. */
export const APP_SIGN_IN: readonly SwapProvider[] = ["zed", "kiro"];

/** `auto --threshold N`: 50 to 100, the CLI's default 95; the stepper moves in 5s, as Codex's. */
export const SWAP_RULE: ThresholdRule = { min: 50, max: 100, step: 5 };

/** The CLI's threshold before the feed has one (macOS `SwapProviders.defaultThreshold`): the
 *  stepper shows it, so − and + work on a first run. */
export const SWAP_DEFAULT_THRESHOLD = 95;

export function isSwapProvider(id: string): id is SwapProvider {
  return (SWAP_PROVIDERS as readonly string[]).includes(id);
}

export function swapBase(provider: SwapProvider): string[] {
  return ["ai", "--provider", provider];
}

/** `switch N [--reopen] --json`. */
export function switchArgs(provider: SwapProvider, num: number, reopen = false): string[] {
  return [...swapBase(provider), "switch", String(num), ...(reopen ? ["--reopen"] : []), "--json"];
}

/** `auto on|off --json` or `auto --threshold N --json`. */
export function autoArgs(provider: SwapProvider, change: { on: boolean } | { threshold: number }): string[] {
  const words = "on" in change ? [change.on ? "on" : "off"] : ["--threshold", String(change.threshold)];
  return [...swapBase(provider), "auto", ...words, "--json"];
}

/** `add-key - [--alias A] --json`: the key goes on stdin, never in argv (Grok only). */
export function addKeyArgs(alias: string): string[] {
  const name = alias.trim();
  return [...swapBase("grok"), "add-key", "-", ...(name ? ["--alias", name] : []), "--json"];
}

/** A switch the CLI refused because the tool's app is open (`code: "appRunning"`, exit 3). */
export interface AppRunning {
  app: string;
  pids: number[];
}

/** The `appRunning` error in a command's stdout, or null for any other outcome. */
export function appRunningOf(stdout: string): AppRunning | null {
  let value: unknown;
  try {
    value = JSON.parse(stdout.trim());
  } catch {
    return null;
  }
  const error = (value as { error?: unknown } | null)?.error as Record<string, unknown> | undefined;
  if (!error || error.code !== "appRunning") return null;
  const app = typeof error.app === "string" && error.app ? error.app : "the app";
  const pids = Array.isArray(error.pids) ? error.pids.filter((p): p is number => typeof p === "number") : [];
  return { app, pids };
}

/** The question before a switch quits the app and reopens it on the new account. */
export function quitToSwitch(app: string): { title: string; message: string; okLabel: string } {
  return { title: `Quit ${app} to switch?`, message: "It reopens on the new account.", okLabel: "Quit and Reopen" };
}

/** `switch --json`'s `runningCli`: the tool's CLI processes still running on the old account. */
export function runningCliOf(out: object): number[] {
  const pids = (out as { runningCli?: unknown }).runningCli;
  return Array.isArray(pids) ? pids.filter((p): p is number => typeof p === "number") : [];
}

/** What a switch tells about CLI sessions already running. Grok picks the change up by itself. */
export function runningCliWarning(provider: SwapProvider, name: string, pids: readonly number[]): string | null {
  if (pids.length === 0 || provider !== "copilot") return null;
  return `GitHub Copilot sessions already running stay on the old account. Restart them to use ${name}.`;
}

/** `auto --json`: the policy as the CLI keeps it. */
export function parseAuto(out: object): { on: boolean; threshold: number | null } | null {
  const v = out as { autoSwitch?: unknown; threshold?: unknown };
  if (typeof v.autoSwitch !== "boolean") return null;
  return { on: v.autoSwitch, threshold: typeof v.threshold === "number" ? v.threshold : null };
}

/** `feed` with `id`'s auto-switch replaced, so the pages show a change before the next read. */
export function withAuto(feed: Feed, id: string, auto: { on: boolean; threshold: number | null }): Feed {
  return { ...feed, providers: feed.providers.map((p) => (p.id === id ? { ...p, autoSwitch: { ...auto } } : p)) };
}

/** Remove's question: the account goes from this PC only, synced copies elsewhere stay. */
export const REMOVE_MESSAGE =
  "HaryX forgets this account on this PC. The sign-in the tool uses now is left alone, and copies synced to your other machines stay.";

/** Zed and Kiro sign in inside their app: HaryX opens it and waits for the new sign-in (up to 10
 *  minutes). `app` is the app's name (macOS `SwapProviders.appAddTitle`). */
export function appAdd(app: string): { title: string; message: string; okLabel: string } {
  return {
    title: `Sign in in ${app}, then come back`,
    message: `HaryX opens ${app} and waits up to 10 minutes for the new sign-in. If ${app} is open, it quits and reopens first.`,
    okLabel: `Open ${app}`,
  };
}

/** The line shown once Grok's or Copilot's own sign-in has opened (macOS `signInSubtitle`). */
export const SIGN_IN_LINE: Record<"grok" | "copilot", string> = {
  grok: "Grok Build is signing you in. Your browser should open; sign in there with the account to add.",
  copilot: "GitHub Copilot CLI is signing you in. Follow its steps here; your browser opens GitHub.",
};

/** Auto-switch's caption, footer and the flyout switch's tooltip, the same words as macOS. */
export const AUTO_FOOTER = "Checks every 5 minutes, even with HaryX closed.";
export function autoCaption(name: string): string {
  return `Moves ${name} to the signed-in account with the most left when the one in use reaches the line.`;
}
export function autoHelp(name: string, threshold: number): string {
  return `Switch ${name} to the account with the most left when the one in use passes ${Math.round(threshold)}%. ${AUTO_FOOTER}`;
}

/** The line under a card's name: Zed's user id (its name stands in for it until it has an alias). */
export function swapDetail(a: FeedAccount): string | null {
  if (a.provider !== "zed") return null;
  return a.email && a.email !== a.label ? `User ID ${a.email}` : "User ID";
}

/** Whether a sign-in again (`login N`) applies: every tool's own sign-in, never keys. */
export function swapOffersSignIn(a: FeedAccount): boolean {
  return isSwapProvider(a.provider) && a.credential !== "api_key";
}

/** Doctor's warnings for one provider (`doctor --json` `warnings`; Copilot's GH_TOKEN and the like). */
export function warningsFor(warnings: readonly { provider: string; message: string }[] | null | undefined, id: string): string[] {
  return (warnings ?? []).filter((w) => w.provider === id).map((w) => w.message);
}
