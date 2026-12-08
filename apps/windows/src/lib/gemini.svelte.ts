// Gemini CLI accounts for the dashboard: the list, the doctor's verdict and the last error or
// switch warnings. Its own small store, so the Claude calls never carry `--provider`.

import { ask } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import { isFailure, parseCli } from "./account";
import { actions } from "./actions";
import { describeError, type Described } from "./errors";
import {
  GEMINI,
  addKeyArgs,
  addVertexArgs,
  aliasArgs,
  geminiName,
  parseGeminiList,
  type GeminiAccount,
  type GeminiDoctor,
  type GeminiList,
  type GeminiResult,
} from "./gemini";
import { feed } from "./feed.svelte";
import { store } from "./store.svelte";

class GeminiStore {
  list = $state<GeminiList | null>(null);
  doctor = $state<GeminiDoctor | null>(null);
  loading = $state(false);
  /** The last failed command, shown inline in the pane. */
  error = $state<Described | null>(null);
  /** The last switch's warnings (a project `.env` or a shell variable that will win). */
  warnings = $state<string[]>([]);

  accounts = $derived(this.list?.accounts ?? []);

  /** One feed read of Gemini (or `list --json` on a haryx without the feed). */
  load(): Promise<void> {
    return feed.refresh(["gemini"]);
  }

  /** `list --json`: an older haryx's way to list. */
  /** Resolves to the failure's text, or null. */
  async loadOwn(): Promise<string | null> {
    this.loading = true;
    try {
      this.list = parseGeminiList(await api.json<unknown>([...GEMINI, "list", "--json"]));
      this.error = null;
    } catch (e) {
      this.error = describeError(e, "Couldn't read your Gemini accounts");
    } finally {
      this.loading = false;
    }
    return this.error?.text ?? null;
  }

  async checkDoctor() {
    try {
      this.doctor = await api.json<GeminiDoctor>([...GEMINI, "doctor", "--json"]);
    } catch {
      // Quietly, as macOS: a failed check is no banner; the list's own error says what is wrong.
    }
  }

  /** Run one mutating command; the CLI's error stays inline, success reloads the list. */
  async #mutate(label: string, args: string[], stdin?: string): Promise<GeminiResult | null> {
    store.busy = label;
    try {
      const r = await api.haryx(args, stdin);
      const out = parseCli<GeminiResult>(r);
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

  async addKey(alias: string, key: string): Promise<boolean> {
    const r = await this.#mutate("Adding API key", addKeyArgs(alias), `${key.trim()}\n`);
    if (r) store.flash(`Added ${geminiName(r.account)}`);
    return r != null;
  }

  async addVertex(project: string, location: string, key: string, alias: string): Promise<boolean> {
    const k = key.trim();
    const r = await this.#mutate("Adding Vertex project", addVertexArgs(project, location, k !== "", alias), k ? `${k}\n` : undefined);
    if (r) store.flash(`Added ${geminiName(r.account)}`);
    return r != null;
  }

  async makeDefault(a: GeminiAccount) {
    const r = await this.#mutate(`Switching to ${geminiName(a)}`, [...GEMINI, "switch", String(a.num), "--json"]);
    if (!r) return;
    this.warnings = r.warnings ?? [];
    store.flash(`Gemini now uses ${geminiName(a)}`);
  }

  rename(a: GeminiAccount, alias: string): Promise<boolean> {
    return this.#mutate("Renaming", aliasArgs(a.num, alias)).then((r) => r != null);
  }

  async remove(a: GeminiAccount) {
    const ok = await ask("HaryX forgets this account and its stored key.", {
      title: `Remove ${geminiName(a)}?`,
      kind: "warning",
      okLabel: "Remove",
      cancelLabel: "Cancel",
    });
    if (!ok) return;
    if (await this.#mutate("Removing", [...GEMINI, "remove", String(a.num), "--json"])) {
      store.flash(`Removed ${geminiName(a)}`);
    }
  }

  /** `haryx ai --provider gemini run N` in a terminal in a folder the user picks. */
  async runInFolder(a: GeminiAccount) {
    const folder = await actions.chooseFolder("Run Gemini here");
    if (folder) await actions.terminal({ kind: "gemini-run-as", slot: a.num }, folder);
  }
}

export const gemini = new GeminiStore();
