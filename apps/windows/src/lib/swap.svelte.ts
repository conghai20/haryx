// Grok, GitHub Copilot, Zed and Kiro accounts' actions (swap.ts has the words): each runs
// `haryx ai --provider <id> …` and reads the feed again for that provider after. A switch the CLI
// refuses because the app is open asks to quit it and runs again with `--reopen`.

import { ask } from "@tauri-apps/plugin-dialog";
import { isFailure, parseCli } from "./account";
import { actions } from "./actions";
import { api } from "./api";
import { describeError, type Described } from "./errors";
import { feed } from "./feed.svelte";
import { providerName, type FeedAccount } from "./feed";
import { aliasArgs } from "./gemini";
import { store } from "./store.svelte";
import {
  REMOVE_MESSAGE,
  APP_SIGN_IN,
  appAdd,
  SIGN_IN_LINE,
  addKeyArgs,
  appRunningOf,
  autoArgs,
  parseAuto,
  quitToSwitch,
  runningCliOf,
  runningCliWarning,
  swapBase,
  switchArgs,
  withAuto,
  type SwapProvider,
} from "./swap";

class SwapStore {
  /** The last failed command per provider, shown in its notices. */
  error = $state<Record<string, Described | null>>({});
  /** A switch's warning per provider: Copilot sessions still on the old account. */
  warning = $state<Record<string, string | null>>({});

  dismissError(id: string) {
    this.error = { ...this.error, [id]: null };
  }

  dismissWarning(id: string) {
    this.warning = { ...this.warning, [id]: null };
  }

  /** Run one command; failures stay inline. Resolves to its JSON and stdout, or null. */
  async #run(provider: SwapProvider, label: string, args: string[], stdin?: string): Promise<{ out: object; stdout: string } | null> {
    store.busy = label;
    try {
      const r = await api.haryx(args, stdin);
      const out = parseCli<object>(r);
      if (!r.ok || isFailure(out)) {
        if (appRunningOf(r.stdout)) return { out, stdout: r.stdout };
        this.error = { ...this.error, [provider]: describeError(isFailure(out) ? out.message : r.message, `${label} failed`) };
        return null;
      }
      this.error = { ...this.error, [provider]: null };
      return { out, stdout: r.stdout };
    } catch (e) {
      this.error = { ...this.error, [provider]: describeError(e, `${label} failed`) };
      return null;
    } finally {
      store.busy = null;
      await feed.refresh([provider]);
    }
  }

  async switchTo(provider: SwapProvider, a: FeedAccount) {
    const label = `Switching to ${a.label}`;
    let r = await this.#run(provider, label, switchArgs(provider, a.num));
    const running = r ? appRunningOf(r.stdout) : null;
    if (running) {
      const q = quitToSwitch(running.app);
      if (!(await ask(q.message, { title: q.title, kind: "warning", okLabel: q.okLabel, cancelLabel: "Cancel" }))) return;
      r = await this.#run(provider, label, switchArgs(provider, a.num, true));
      if (r && appRunningOf(r.stdout)) r = null;
    }
    if (!r) return;
    this.warning = { ...this.warning, [provider]: runningCliWarning(provider, a.label, runningCliOf(r.out)) };
    store.flash(`${feed.provider(provider)?.name ?? provider} now uses ${a.label}`);
  }

  /** `add` (or `login N` for `again`) in a terminal: Grok and Copilot run their own sign-in there;
   *  Zed and Kiro open and HaryX waits for the sign-in, after asking. */
  async signIn(provider: SwapProvider, again: FeedAccount | null = null) {
    if (APP_SIGN_IN.includes(provider)) {
      const words = appAdd(feed.provider(provider)?.name ?? providerName(provider));
      const ok = await ask(words.message, { title: words.title, okLabel: words.okLabel, cancelLabel: "Cancel" });
      if (!ok) return;
    }
    await actions.terminal({ kind: "swap-add", provider, again: again?.num ?? null });
    if (provider === "grok" || provider === "copilot") store.flash(SIGN_IN_LINE[provider]);
  }

  async addKey(alias: string, key: string): Promise<boolean> {
    const r = await this.#run("grok", "Adding API key", addKeyArgs(alias), `${key.trim()}\n`);
    if (r) store.flash("Added the Grok API key");
    return r != null;
  }

  async rename(provider: SwapProvider, a: FeedAccount, alias: string): Promise<boolean> {
    return (await this.#run(provider, "Renaming", aliasArgs(a.num, alias, swapBase(provider)))) != null;
  }

  async remove(provider: SwapProvider, a: FeedAccount) {
    const ok = await ask(REMOVE_MESSAGE, { title: `Remove ${a.label}?`, kind: "warning", okLabel: "Remove", cancelLabel: "Cancel" });
    if (!ok) return;
    if (await this.#run(provider, "Removing", [...swapBase(provider), "remove", String(a.num), "--json"])) store.flash(`Removed ${a.label}`);
  }

  /** Auto-switch on or off, or its threshold; the pages show the CLI's answer at once. */
  async setAuto(provider: SwapProvider, change: { on: boolean } | { threshold: number }) {
    const name = feed.provider(provider)?.name ?? provider;
    const label = "on" in change ? `Turning ${change.on ? "on" : "off"} ${name} auto-switch` : `Changing ${name} auto-switch`;
    store.busy = label;
    try {
      const r = await api.haryx(autoArgs(provider, change));
      const out = parseCli<object>(r);
      const auto = r.ok && !isFailure(out) ? parseAuto(out) : null;
      if (!auto) {
        this.error = { ...this.error, [provider]: describeError(isFailure(out) ? out.message : r.message, `${label} failed`) };
        return;
      }
      this.error = { ...this.error, [provider]: null };
      if (feed.feed) feed.feed = withAuto(feed.feed, provider, auto);
    } catch (e) {
      this.error = { ...this.error, [provider]: describeError(e, `${label} failed`) };
    } finally {
      store.busy = null;
    }
  }
}

export const swap = new SwapStore();
