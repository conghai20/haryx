// One account's actions on the merged AI pages, for any non-Claude provider: each runs through that
// provider's store (Codex, Gemini, Antigravity), which refreshes the feed for its provider after.
// A provider the app has no store for runs `haryx ai --provider <id> switch|alias|remove N --json`.

import { ask } from "@tauri-apps/plugin-dialog";
import { isFailure, parseCli } from "./account";
import { api } from "./api";
import { antigravity } from "./antigravity.svelte";
import { codex } from "./codex.svelte";
import { codexKind } from "./codex";
import { feed } from "./feed.svelte";
import { tightestWindow, type FeedAccount } from "./feed";
import { gemini } from "./gemini.svelte";
import { aliasArgs, geminiKind } from "./gemini";
import { quotaMood, type Mood } from "./mascot";
import { store } from "./store.svelte";


const base = (provider: string) => ["ai", "--provider", provider];

const codexOf = (a: FeedAccount) => codex.accounts.find((x) => x.num === a.num) ?? null;
const geminiOf = (a: FeedAccount) => gemini.accounts.find((x) => x.num === a.num) ?? null;
const agyOf = (a: FeedAccount) => antigravity.accounts?.find((x) => x.num === a.num) ?? null;

/** The mascot's species seed, as the per-provider panes seeded it (so mascots stay the same). */
/** The account's mascot key: its saved style's key (synced), else the seed of its hashed species. The
 * same keys macOS uses (`Feed.Account.mascotKey`), so a choice made on one shows on the other. */
export function seedOf(a: FeedAccount): string {
  if (a.provider === "gemini") return `gemini|${a.num}`;
  if (a.provider === "codex") return `codex|${a.email ?? (a.keyHint ? `key-${a.keyHint}` : `num-${a.num}`)}`;
  return `${a.provider}|${a.email ?? a.num}`;
}

export function moodOf(a: FeedAccount): Mood {
  const used = tightestWindow(a.windows)?.pct;
  return quotaMood(a.signedIn, used == null ? null : Math.max(0, Math.round(100 - used)));
}

/** The line under the name: the kind of sign-in ("ChatGPT Plus", "API key …abcd", "Vertex p (l)") or the email. */
export function detailOf(a: FeedAccount): string {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return a.email && a.email !== a.label ? `${a.email} · ${codexKind(c)}` : codexKind(c);
  const g = a.provider === "gemini" ? geminiOf(a) : null;
  if (g) return geminiKind(g);
  if (a.email && a.email !== a.label) return a.email;
  return a.keyHint ? `Key …${a.keyHint}` : a.signedIn ? (a.email ?? "") : "Not signed in";
}

/** "Switch", or Gemini's "Make Default"; null when the provider has no account in use to move. */
export function switchLabel(a: FeedAccount): string | null {
  if (a.active || !feed.provider(a.provider)?.supports.switch) return null;
  if (a.provider === "codex" && !a.signedIn) return null;
  return a.provider === "gemini" ? "Make Default" : "Switch";
}

/** What a signed-out account offers; null when nothing signs it in again. */
export function signInLabel(a: FeedAccount): string | null {
  if (a.provider === "antigravity") return a.signedIn ? "Sign In Again" : "Sign In";
  if (a.provider === "codex" && a.credential === "chatgpt") return "Sign In Again";
  return null;
}

export function canRun(a: FeedAccount): boolean {
  return ["codex", "gemini", "antigravity"].includes(a.provider) && a.signedIn;
}

async function runGeneric(label: string, args: string[], provider: string): Promise<boolean> {
  store.busy = label;
  try {
    const r = await api.haryx(args);
    const out = parseCli<object>(r);
    if (!r.ok || isFailure(out)) {
      store.fail(isFailure(out) ? out.message : r.message, `${label} failed`);
      return false;
    }
    await feed.refresh([provider]);
    return true;
  } catch (e) {
    store.fail(e, `${label} failed`);
    return false;
  } finally {
    store.busy = null;
  }
}

export async function switchTo(a: FeedAccount): Promise<void> {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return codex.switchTo(c);
  const g = a.provider === "gemini" ? geminiOf(a) : null;
  if (g) return gemini.makeDefault(g);
  if (await runGeneric(`Switching to ${a.label}`, [...base(a.provider), "switch", String(a.num), "--json"], a.provider)) {
    store.flash(`${feed.provider(a.provider)?.name ?? a.provider} now uses ${a.label}`);
  }
}

export async function signIn(a: FeedAccount): Promise<void> {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return codex.signIn(c);
  const g = a.provider === "antigravity" ? agyOf(a) : null;
  if (g) return antigravity.signIn(g);
}

export async function runInFolder(a: FeedAccount): Promise<void> {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return codex.runInFolder(c);
  const g = a.provider === "gemini" ? geminiOf(a) : null;
  if (g) return gemini.runInFolder(g);
  const x = a.provider === "antigravity" ? agyOf(a) : null;
  if (x) return antigravity.runInFolder(x);
}

export function rename(a: FeedAccount, alias: string): Promise<boolean> {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return codex.rename(c, alias);
  const g = a.provider === "gemini" ? geminiOf(a) : null;
  if (g) return gemini.rename(g, alias);
  const x = a.provider === "antigravity" ? agyOf(a) : null;
  if (x) return antigravity.rename(x, alias);
  return runGeneric("Renaming", aliasArgs(a.num, alias, base(a.provider)), a.provider);
}

export async function remove(a: FeedAccount): Promise<void> {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return codex.remove(c);
  const g = a.provider === "gemini" ? geminiOf(a) : null;
  if (g) return gemini.remove(g);
  const x = a.provider === "antigravity" ? agyOf(a) : null;
  if (x) return antigravity.remove(x);
  const ok = await ask("HaryX forgets this account.", { title: `Remove ${a.label}?`, kind: "warning", okLabel: "Remove", cancelLabel: "Cancel" });
  if (ok && (await runGeneric("Removing", [...base(a.provider), "remove", String(a.num), "--json"], a.provider))) {
    store.flash(`Removed ${a.label}`);
  }
}
