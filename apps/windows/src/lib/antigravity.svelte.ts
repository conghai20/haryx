// Antigravity CLI accounts for the dashboard: the list, each account's quota, the doctor's verdict
// and the last error. Its own small store, like gemini.svelte.ts.

import { ask } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import { isFailure, parseCli } from "./account";
import { actions } from "./actions";
import { describeError, type Described } from "./errors";
import { aliasArgs, doctorProblem } from "./gemini";
import {
  ANTIGRAVITY,
  addArgs,
  antigravityName,
  antigravitySignInTitle,
  leadAccount,
  parseAntigravityList,
  parseAntigravityUsage,
  type AccountQuota,
  type AntigravityAccount,
  type AntigravityDoctor,
  type AntigravityResult,
} from "./antigravity";
import { feed } from "./feed.svelte";
import { store } from "./store.svelte";

class AntigravityStore {
  /** null until the first list is read. */
  accounts = $state<AntigravityAccount[] | null>(null);
  /** Quota by account number; null until the first usage read finishes. */
  usage = $state<Map<number, AccountQuota> | null>(null);
  doctor = $state<AntigravityDoctor | null>(null);
  loading = $state(false);
  usageLoading = $state(false);
  /** The last failed command, shown inline in the pane. */
  error = $state<Described | null>(null);
  /** A run without an account starts as `next`, the account with the most quota left. */
  autoSwitch = $state(false);
  /** From the last usage read; null until then or when no quota could be read. */
  next = $state<number | null>(null);

  /** The account to lead with: the one with the most quota left, else the first signed in. */
  lead = $derived(this.accounts ? leadAccount(this.accounts, this.next) : null);

  problem = $derived(this.doctor ? doctorProblem(this.doctor, "Antigravity CLI") : null);

  // Bumped on every usage read; a read that is no longer the latest drops its result.
  #usageGeneration = 0;

  /** One feed read of Antigravity, quota included (or the old commands on a haryx without the feed). */
  load(): Promise<void> {
    return feed.refresh(["antigravity"]);
  }

  refresh(): Promise<void> {
    return this.load();
  }

  /** `list --json`: an older haryx's way to list. */
  /** Resolves to the failure's text, or null. */
  async loadOwn(): Promise<string | null> {
    this.loading = true;
    try {
      const list = parseAntigravityList(await api.json<unknown>([...ANTIGRAVITY, "list", "--json"]));
      this.accounts = list.accounts;
      this.autoSwitch = list.autoSwitch;
      this.error = null;
    } catch (e) {
      this.error = describeError(e, "Couldn't read your Antigravity accounts");
    } finally {
      this.loading = false;
    }
    return this.error?.text ?? null;
  }

  /** Google's quota per account; up to ~30 s, so only on mount and Refresh, never polled. */
  async loadUsage() {
    const mine = ++this.#usageGeneration;
    this.usageLoading = true;
    try {
      const usage = parseAntigravityUsage(await api.json<unknown>([...ANTIGRAVITY, "usage", "--json"]));
      if (mine === this.#usageGeneration) {
        this.usage = usage.quota;
        this.next = usage.next;
      }
    } catch (e) {
      if (mine === this.#usageGeneration) this.error = describeError(e, "Couldn't read Antigravity quota");
    } finally {
      if (mine === this.#usageGeneration) this.usageLoading = false;
    }
  }

  /** An older haryx: the list, then its quota. */
  /** Resolves to the list's failure text, or null. */
  async refreshOwn(): Promise<string | null> {
    const error = await this.loadOwn();
    if (!error && this.accounts?.length) await this.loadUsage();
    return error;
  }

  async checkDoctor() {
    try {
      this.doctor = await api.json<AntigravityDoctor>([...ANTIGRAVITY, "doctor", "--json"]);
    } catch {
      // Quietly, as macOS: a failed check is no banner; the list's own error says what is wrong.
    }
  }

  /** Turns "Run picks most quota" (the CLI's `auto`) on or off; shown at once, put back if the CLI refuses. */
  async setAutoSwitch(on: boolean) {
    this.autoSwitch = on;
    try {
      const r = await api.json<{ autoSwitch?: unknown }>([...ANTIGRAVITY, "auto", on ? "on" : "off", "--json"]);
      this.autoSwitch = r.autoSwitch === true;
      this.error = null;
    } catch (e) {
      this.autoSwitch = !on;
      this.error = describeError(e, "Couldn't change Run picks most quota");
    }
  }

  /** Run one mutating command; the CLI's error stays inline, success reloads the list. */
  async #mutate(label: string, args: string[]): Promise<AntigravityResult | null> {
    store.busy = label;
    try {
      const r = await api.haryx(args);
      const out = parseCli<AntigravityResult>(r);
      if (!r.ok || isFailure(out)) {
        this.error = describeError(isFailure(out) ? out.message : r.message, `${label} failed`);
        return null;
      }
      this.error = null;
      await this.load();
      return out;
    } catch (e) {
      this.error = describeError(e, `${label} failed`);
      return null;
    } finally {
      store.busy = null;
    }
  }

  /** `add`, then sign the new account in with Google in HaryX's sign-in window. */
  async add(alias: string): Promise<AntigravityAccount | null> {
    const r = await this.#mutate("Adding account", addArgs(alias));
    if (!r) return null;
    store.flash(`Added ${antigravityName(r.account)}`);
    await this.signIn(r.account);
    return r.account;
  }

  /**
   * `login N --until-signed-in` in HaryX's sign-in window, which ends once the Google sign-in is
   * saved. Its success arrives as `antigravity-signed-in` (`runs.svelte.ts`), which reloads the list.
   */
  async signIn(a: AntigravityAccount) {
    try {
      await api.antigravityLoginStart(a.num, antigravitySignInTitle(a));
      await api.hideFlyout().catch(() => {});
    } catch (e) {
      store.fail(e, "Couldn't open the Antigravity sign-in window");
    }
  }

  rename(a: AntigravityAccount, alias: string): Promise<boolean> {
    return this.#mutate("Renaming", aliasArgs(a.num, alias, ANTIGRAVITY)).then((r) => r != null);
  }

  async remove(a: AntigravityAccount) {
    const ok = await ask("Removes the account and its Antigravity profile: its sign-in, conversations and settings on this PC.", {
      title: `Remove ${antigravityName(a)}?`,
      kind: "warning",
      okLabel: "Remove",
      cancelLabel: "Cancel",
    });
    if (!ok) return;
    if (await this.#mutate("Removing", [...ANTIGRAVITY, "remove", String(a.num), "--json"])) {
      store.flash(`Removed ${antigravityName(a)}`);
    }
  }

  /** `haryx ai --provider antigravity run N` in a terminal in a folder the user picks. */
  async runInFolder(a: AntigravityAccount) {
    const folder = await actions.chooseFolder("Run Antigravity here");
    if (folder) await actions.terminal({ kind: "antigravity-run-as", slot: a.num }, folder);
  }
}

export const antigravity = new AntigravityStore();
