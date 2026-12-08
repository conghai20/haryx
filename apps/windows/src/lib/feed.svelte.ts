// Every non-Claude provider's accounts for both windows, from one poll of
// `haryx ai accounts --only <shown ids> --json` (feed.ts). The Codex, Gemini and Antigravity stores
// no longer list on their own: each refresh hands them their accounts, decoded from `extras` with
// their own parsers, and their actions call back here for one provider. Claude stays on the main
// store. A haryx without `ai accounts` is retried once with the bundled copy; failing that the
// stores read their old per-provider commands and the AI pages say haryx needs updating.

import { api } from "./api";
import { antigravity } from "./antigravity.svelte";
import { codex } from "./codex.svelte";
import { describeError, type Described } from "./errors";
import {
  FEED_PROVIDERS,
  FILTER_KEY,
  OPEN_ROW_KEY,
  COLLAPSED_PROVIDERS_KEY,
  parseCollapsed,
  antigravityListFrom,
  antigravityNext,
  antigravityQuota,
  codexListFrom,
  feedArgs,
  geminiListFrom,
  isUnknownCommand,
  legacyFeed,
  mergeFeed,
  migrateOpenRow,
  parseFeed,
  readKey,
  shownProviders,
  writeKey,
  type Feed,
  type FeedProvider,
} from "./feed";
import { gemini } from "./gemini.svelte";
import { store } from "./store.svelte";

export const OUTDATED_NOTICE = "This haryx is older than the app: update it to see Gemini, Antigravity and Codex accounts here.";

export type AddRequest = "codex-key" | "gemini-key" | "gemini-vertex" | "antigravity";

/** Thrown when neither the haryx in use nor a bundled one knows `ai accounts`. */
class Outdated extends Error {}

class FeedStore {
  feed = $state<Feed | null>(null);
  loading = $state(false);
  /** The last failed read (not an older haryx: that is `outdated`). */
  error = $state<Described | null>(null);
  /** No haryx this app can run has `ai accounts`: the stores read their own commands. */
  outdated = $state(false);
  /** The flyout's open row: a provider id (the tabbed version's saved tab, migrated). */
  openRow = $state(readKey(OPEN_ROW_KEY) ?? "claude");
  /** An add dialog the Accounts page opens (the page header's Add Account menu, a section's Add). */
  addRequest = $state<AddRequest | null>(null);
  /** Accounts, Usage and Sessions show "all" or one provider. */
  filter = $state(readKey(FILTER_KEY) ?? "all");
  /** Provider sections folded on Accounts and Usage. */
  collapsed = $state<string[]>(parseCollapsed(readKey(COLLAPSED_PROVIDERS_KEY)));

  toggleCollapsed(id: string) {
    this.collapsed = this.collapsed.includes(id) ? this.collapsed.filter((x) => x !== id) : [...this.collapsed, id];
    writeKey(COLLAPSED_PROVIDERS_KEY, JSON.stringify(this.collapsed));
  }

  hidden = $derived<string[]>(store.prefs?.providersHidden ?? []);
  /** Providers on the AI pages and in the flyout, in order (Claude included when it has accounts). */
  shown = $derived<string[]>(shownProviders(this.feed, this.hidden, store.accounts.length));
  /** The filter as it applies: "all" when its provider is no longer shown or only one is. */
  current = $derived(this.shown.length > 1 && this.shown.includes(this.filter) ? this.filter : "all");

  /** After the bundled haryx answered once, ask it directly. */
  #bundled = false;

  provider(id: string): FeedProvider | null {
    return this.feed?.providers.find((p) => p.id === id) ?? null;
  }

  accounts(id: string) {
    return (this.feed?.accounts ?? []).filter((a) => a.provider === id);
  }

  /** Whether `id`'s section shows under the current filter. */
  passes(id: string): boolean {
    return this.current === "all" || this.current === id;
  }

  setFilter(id: string) {
    this.filter = id;
    writeKey(FILTER_KEY, id);
  }

  setOpenRow(id: string) {
    this.openRow = id;
    writeKey(OPEN_ROW_KEY, id);
  }

  /** Re-read `ids` (default: every feed provider not hidden). Actions pass their own provider. */
  // ponytail: overlapping reads apply in the order they finish; add a generation per provider if a
  // slow poll ever lands after an action's read.
  async refresh(ids: readonly string[] = FEED_PROVIDERS.filter((id) => !this.hidden.includes(id))) {
    const want = ids.filter((id) => id !== "claude");
    if (want.length === 0) return;
    if (this.outdated) return this.#legacy(want);
    this.loading = true;
    try {
      const fresh = parseFeed(await this.#read(feedArgs(want)));
      this.feed = mergeFeed(this.feed, fresh, want);
      this.#handOut(fresh, want);
      this.error = null;
    } catch (e) {
      if (e instanceof Outdated) {
        this.outdated = true;
        await this.#legacy(want);
      } else {
        this.error = describeError(e, "Couldn't read your accounts");
      }
    } finally {
      this.loading = false;
    }
  }

  /** Poll on the app's refresh interval while this window is visible. Returns the stop. */
  start(): () => void {
    void this.refresh();
    void codex.loadAuto();
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      timer = setTimeout(
        () => {
          // Antigravity's quota is a Google call per account: read on open, on Refresh and after
          // an action, never on the timer (as macOS).
          const polled = FEED_PROVIDERS.filter((id) => id !== "antigravity" && !this.hidden.includes(id));
          if (!document.hidden) void this.refresh(polled);
          tick();
        },
        (store.prefs?.refreshSeconds ?? 60) * 1000,
      );
    };
    tick();
    return () => clearTimeout(timer);
  }

  async #read(args: string[]): Promise<unknown> {
    if (this.#bundled) return api.jsonBundled<unknown>(args);
    try {
      return await api.json<unknown>(args);
    } catch (e) {
      if (!isUnknownCommand(String(e))) throw e;
    }
    try {
      const value = await api.jsonBundled<unknown>(args);
      this.#bundled = true;
      return value;
    } catch {
      throw new Outdated();
    }
  }

  /** Each store gets its own model; the open row leaves the tabbed version's `google` behind. */
  #handOut(fresh: Feed, ids: readonly string[]) {
    const error = (id: string) => fresh.providers.find((p) => p.id === id)?.error;
    if (ids.includes("codex")) {
      const list = codexListFrom(fresh);
      if (list) codex.list = list;
      codex.error = error("codex") ? describeError(error("codex"), "Couldn't read your Codex accounts") : codex.error;
    }
    if (ids.includes("gemini")) {
      const list = geminiListFrom(fresh);
      if (list) gemini.list = list;
    }
    if (ids.includes("antigravity")) {
      const list = antigravityListFrom(fresh);
      if (list) {
        antigravity.accounts = list.accounts;
        antigravity.autoSwitch = list.autoSwitch;
        antigravity.usage = antigravityQuota(fresh);
        antigravity.next = antigravityNext(fresh);
      }
      if (this.openRow === "google") this.setOpenRow(migrateOpenRow("google", (list?.accounts.length ?? 0) > 0));
    }
  }

  /** The old per-provider commands, for a haryx without the feed. */
  async #legacy(ids: readonly string[]) {
    this.loading = true;
    try {
      await Promise.all([
        ids.includes("codex") ? codex.loadOwn() : null,
        ids.includes("gemini") ? gemini.loadOwn() : null,
        ids.includes("antigravity") ? antigravity.refreshOwn() : null,
      ]);
      const old = legacyFeed({ codex: codex.list, gemini: gemini.list, antigravity });
      this.feed = mergeFeed(this.feed, old, ids);
      if (this.openRow === "google") this.setOpenRow(migrateOpenRow("google", (antigravity.accounts?.length ?? 0) > 0));
    } finally {
      this.loading = false;
    }
  }
}

export const feed = new FeedStore();
