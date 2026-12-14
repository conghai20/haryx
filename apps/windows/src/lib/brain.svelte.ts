// Second brain's state for the page and the flyout row: the last status, the running action and
// the last failure's words. Every status the backend reads reaches every window as `brain-status`.

import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { parseBrainStatus, type BrainAction, type BrainStatus } from "./brain";

/** How often the page or the flyout reads the status while it is visible. */
const POLL_MS = 30_000;

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

class BrainStore {
  status = $state<BrainStatus | null>(null);
  /** The running action in words ("Setting up"), or null. */
  busy = $state<string | null>(null);
  /** The last failed command's message, shown inline on the page. */
  error = $state<string | null>(null);
  /** Why the status could not be read; shown only while there is no status at all. */
  loadError = $state<string | null>(null);
  #listening = false;

  async load(): Promise<void> {
    try {
      this.status = parseBrainStatus(await api.brain({ action: "status" }));
      this.loadError = null;
    } catch (e) {
      this.loadError = message(e);
    }
  }

  /** Run one action; a status it prints is taken as is, otherwise the status is read again. */
  async run(label: string, action: BrainAction): Promise<boolean> {
    this.busy = label;
    this.error = null;
    try {
      const doc = await api.brain(action);
      if (doc && typeof doc === "object" && "configured" in doc) this.status = parseBrainStatus(doc);
      else await this.load();
      return true;
    } catch (e) {
      this.error = message(e);
      return false;
    } finally {
      this.busy = null;
    }
  }

  /** Read now, then every 30 s while the window is visible; returns the stop. */
  watch(): () => void {
    if (!this.#listening) {
      this.#listening = true;
      void listen<unknown>("brain-status", (e) => (this.status = parseBrainStatus(e.payload)));
    }
    void this.load();
    const timer = setInterval(() => {
      if (document.visibilityState === "visible" && !this.busy) void this.load();
    }, POLL_MS);
    // A sign-in done in a terminal shows as soon as the window comes forward.
    const onFocus = () => {
      if (!this.busy) void this.load();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }

  sync = () => this.run("Syncing", { action: "sync" });

  /** Sign in, then sync at once on a set-up PC, so a sign-in error clears now and not at the next
   *  background sync. */
  async signIn(label: string, action: BrainAction): Promise<boolean> {
    const ok = await this.run(label, action);
    if (ok && this.status?.configured) await this.sync();
    return ok;
  }
  open = () => this.run("Opening Obsidian", { action: "open" });
  reveal = (note?: string) => api.brainReveal(note).catch((e) => (this.error = message(e)));
  openNote = (note: string) => api.brainOpenNote(note).catch((e) => (this.error = message(e)));
}

export const brain = new BrainStore();
