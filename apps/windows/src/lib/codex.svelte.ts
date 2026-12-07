// Codex CLI accounts for the dashboard and the flyout: the list, the doctor's verdict, the last
// error and the running-Codex warning after a switch. Its own small store, so the Claude calls
// never carry `--provider`. The backend polls and repairs (src-tauri/src/codex.rs) and sends each
// new list as `codex-changed`.

import { ask } from "@tauri-apps/plugin-dialog";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api } from "./api";
import { isFailure, parseCli } from "./account";
import { actions } from "./actions";
import { describeError, type Described } from "./errors";
import { aliasArgs } from "./gemini";
import {
  CODEX,
  CODEX_EVENT,
  addKeyArgs,
  codexName,
  parseCodexAccount,
  parseCodexList,
  parseDoctor,
  parseSwitched,
  switchArgs,
  type CodexAccount,
  type CodexDoctor,
  type CodexList,
} from "./codex";
import { store } from "./store.svelte";

class CodexStore {
  list = $state<CodexList | null>(null);
  doctor = $state<CodexDoctor | null>(null);
  loading = $state(false);
  /** The last failed command, shown inline in the pane. */
  error = $state<Described | null>(null);
  /** The last switch's warning: Codex sessions already running stay on the old account. */
  warning = $state<string | null>(null);

  /** `auto --json`: switch to the account with the most left when the active one runs low. */
  autoSwitch = $state(false);

  accounts = $derived(this.list?.accounts ?? []);
  active = $derived(this.accounts.find((a) => a.active) ?? null);

  async load() {
    this.loading = true;
    try {
      this.list = parseCodexList(await api.json<unknown>([...CODEX, "list", "--json"]));
      this.error = null;
    } catch (e) {
      this.error = describeError(e, "Couldn't read your Codex accounts");
    } finally {
      this.loading = false;
    }
  }

  async loadAuto() {
    try {
      const r = await api.json<{ autoSwitch?: boolean }>([...CODEX, "auto", "--json"]);
      this.autoSwitch = r.autoSwitch === true;
    } catch {
      // The switch keeps its last state; list errors already show on the pane.
    }
  }

  async setAutoSwitch(on: boolean) {
    this.autoSwitch = on;
    const r = await this.#mutate<{ autoSwitch?: boolean }>(
      on ? "Turning on Codex auto-switch" : "Turning off Codex auto-switch",
      [...CODEX, "auto", on ? "on" : "off", "--json"],
    );
    this.autoSwitch = r ? r.autoSwitch === true : !on;
  }

  async checkDoctor() {
    try {
      this.doctor = parseDoctor(await api.json<unknown>([...CODEX, "doctor", "--json"]));
    } catch (e) {
      this.error = describeError(e, "Couldn't check Codex CLI");
    }
  }

  /** Follow the backend's poll and repairs. Resolves to the unlisten. */
  follow(): Promise<UnlistenFn> {
    return listen<unknown>(CODEX_EVENT, (e) => {
      if (e.payload == null) {
        void this.load();
        return;
      }
      try {
        this.list = parseCodexList(e.payload);
      } catch {
        void this.load();
      }
    });
  }

  /** Run one mutating command; the CLI's error stays inline, success reloads the list. */
  async #mutate<T extends object>(label: string, args: string[], stdin?: string): Promise<T | null> {
    store.busy = label;
    try {
      const r = await api.haryx(args, stdin);
      const out = parseCli<T>(r);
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

  /** The ChatGPT browser sign-in (`add`, or `add --again N` for a signed-out account) in a terminal. */
  async signIn(again: CodexAccount | null = null) {
    await actions.terminal({ kind: "codex-add", again: again?.num ?? null });
  }

  async addKey(alias: string, key: string): Promise<boolean> {
    const r = await this.#mutate<{ account: unknown }>("Adding API key", addKeyArgs(alias), `${key.trim()}\n`);
    if (r) store.flash(`Added ${codexName(parseCodexAccount(r.account))}`);
    return r != null;
  }

  /** `switch N`; keeps the CLI's running-Codex warning on screen until dismissed. */
  async switchTo(a: CodexAccount) {
    const r = await this.#mutate<object>(`Switching to ${codexName(a)}`, switchArgs(a.num));
    if (!r) return;
    const done = parseSwitched(r);
    this.warning = done.warning;
    store.flash(`Codex now uses ${codexName(a)}`);
  }

  rename(a: CodexAccount, alias: string): Promise<boolean> {
    return this.#mutate<object>("Renaming", aliasArgs(a.num, alias, CODEX)).then((r) => r != null);
  }

  async remove(a: CodexAccount) {
    const ok = await ask("HaryX forgets this account and its saved sign-in. The sign-in Codex uses now is left alone.", {
      title: `Remove ${codexName(a)}?`,
      kind: "warning",
      okLabel: "Remove",
      cancelLabel: "Cancel",
    });
    if (!ok) return;
    if (await this.#mutate<object>("Removing", [...CODEX, "remove", String(a.num), "--json"])) {
      store.flash(`Removed ${codexName(a)}`);
    }
  }

  /** `haryx ai --provider codex run N` in a terminal in a folder the user picks. */
  async runInFolder(a: CodexAccount) {
    const folder = await actions.chooseFolder("Run Codex here");
    if (folder) await actions.terminal({ kind: "codex-run-as", slot: a.num }, folder);
  }

  /** `handoff <session> N`: switch, then `codex resume <session>` in a terminal. */
  async handoff(session: string, a: CodexAccount) {
    await actions.terminal({ kind: "codex-handoff", session: session.trim(), slot: a.num });
  }
}

export const codex = new CodexStore();
