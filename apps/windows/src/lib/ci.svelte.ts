// CI secrets for the dashboard: the targets and token accounts (`haryx ai ci status`), and the
// commands that change them. Everything goes through `api.ci` (one checked command at a time). The
// backend keeps the secrets current every 5 minutes on its own and sends each round as the `ci`
// event, so the pane stays fresh without polling here.
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import {
  ciFailure,
  firstFailure,
  parseCiStatus,
  parseCiSync,
  removedText,
  syncSummary,
  type CiAction,
  type CiStatus,
  type CiTarget,
} from "./ci";
import { store } from "./store.svelte";

/** A command's answer: the value, or the plain words for why it failed. */
export type CiOutcome<T> = { ok: true; value: T } | { ok: false; error: string };

const UNREADABLE = "haryx gave an answer HaryX can't read. Update haryx.";

export interface AddRequest {
  repo: string;
  environment: string;
  secret: string;
  /** "best", "group:<name>" or "account:<email>". */
  follow: string;
  /** A GitLab CI/CD variable instead of a GitHub Actions secret. */
  gitlab: boolean;
}

class CiSecrets {
  status = $state<CiStatus | null>(null);
  /** Why the status could not be read (an older haryx without `ai ci`), when it could not. */
  error = $state<string | null>(null);
  loading = $state(false);
  /** The target id being synced or removed, "all" for Sync all, "add" while adding. */
  working = $state<string | null>(null);
  #listening = false;

  async #call<T>(action: CiAction, parse: (v: unknown) => T | null): Promise<CiOutcome<T>> {
    try {
      const answer = await api.ci(action);
      const failure = ciFailure(answer);
      if (failure) return { ok: false, error: failure.message || "haryx ai ci failed." };
      const value = parse(answer);
      return value == null ? { ok: false, error: UNREADABLE } : { ok: true, value };
    } catch (e) {
      return { ok: false, error: String(e) };
    }
  }

  /** Re-read the targets and accounts (local files only), and follow the background rounds. */
  async load() {
    if (!this.#listening) {
      this.#listening = true;
      void listen<{ status: unknown }>("ci", (e) => {
        const status = parseCiStatus(e.payload.status);
        if (status) this.status = status;
      });
    }
    this.loading = true;
    const r = await this.#call({ action: "status" }, parseCiStatus);
    this.loading = false;
    if (r.ok) {
      this.status = r.value;
      this.error = null;
    } else {
      this.error = r.error;
    }
  }

  /** Save a target and push it now. A failed push still saves it (with its error). */
  async add(req: AddRequest): Promise<boolean> {
    const [kind, ...rest] = req.follow.split(":");
    const value = rest.join(":");
    const action: CiAction = {
      action: "add",
      repo: req.repo.trim(),
      environment: req.environment.trim() || null,
      secret: req.secret.trim() || null,
      account: kind === "account" ? value : null,
      group: kind === "group" ? value : null,
      gitlab: req.gitlab,
    };
    this.working = "add";
    const r = await this.#call(action, parseCiSync);
    this.working = null;
    await this.load();
    if (!r.ok) {
      store.flash(r.error, true);
      return false;
    }
    const failed = firstFailure(r.value);
    if (failed) store.flash(`Saved, but the push failed. ${failed}`, true);
    else store.flash(`Added ${r.value.added ?? action.repo}`);
    return true;
  }

  /** Forget a target; with `deleteSecret`, delete the secret on GitHub or GitLab too. */
  async remove(target: CiTarget, deleteSecret: boolean) {
    this.working = target.id;
    const r = await this.#call({ action: "remove", target: target.id, deleteSecret }, (v) => v);
    this.working = null;
    await this.load();
    if (!r.ok) {
      store.flash(r.error, true);
      return;
    }
    store.flash(removedText(target, deleteSecret));
  }

  /** Push now: one target, or all of them. `force` pushes even when the account has not changed. */
  async sync(target: string | null = null, force = false) {
    this.working = target ?? "all";
    const r = await this.#call({ action: "sync", target, force }, parseCiSync);
    this.working = null;
    await this.load();
    if (!r.ok) {
      store.flash(r.error, true);
      return;
    }
    const failed = firstFailure(r.value);
    if (failed) store.flash(failed, true);
    else store.flash(syncSummary(r.value));
  }
}

export const ciSecrets = new CiSecrets();
