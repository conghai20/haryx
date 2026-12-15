// One account's actions on the merged AI pages, for any non-Claude provider: each runs through that
// provider's store (Codex, Gemini, Antigravity), which refreshes the feed for its provider after.
// A provider the app has no store for runs `haryx ai --provider <id> switch|alias|remove N --json`.

import { ask } from "@tauri-apps/plugin-dialog";
import type { MenuItem, MenuSection } from "../components/MenuButton.svelte";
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
import { isSwapProvider, swapDetail, swapOffersSignIn } from "./swap";
import { swap } from "./swap.svelte";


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
  const z = swapDetail(a);
  if (z != null) return z;
  if (a.email && a.email !== a.label) return a.email;
  return a.keyHint ? `Key …${a.keyHint}` : a.signedIn ? (a.email ?? "") : "Not signed in";
}

/** "Switch" (macOS `canSwitch`): a signed-in account not in use, of a provider that switches. */
export function switchLabel(a: FeedAccount): string | null {
  if (a.active || !a.signedIn || !feed.provider(a.provider)?.supports.switch) return null;
  return "Switch";
}

/** Whether the account signs in again (macOS `offersSignIn`): Codex's ChatGPT sign-ins and
 *  Antigravity's Google ones, signed in or not; keys never do. */
export function offersSignIn(a: FeedAccount): boolean {
  return (a.provider === "codex" && a.credential !== "api_key") || a.provider === "antigravity" || swapOffersSignIn(a);
}

/** The card's and side panel's sign-in button; null when nothing signs it in again. */
export function signInLabel(a: FeedAccount): string | null {
  if (!offersSignIn(a)) return null;
  return a.provider === "antigravity" && !a.signedIn ? "Sign in" : "Sign in again";
}

/** Providers with their own store rename (macOS `renameSheet`); others offer no Rename. */
export function canRename(a: FeedAccount): boolean {
  return ["codex", "gemini", "antigravity"].includes(a.provider) || isSwapProvider(a.provider);
}

export interface CardMenuHandlers {
  details: () => void;
  rename: () => void;
  handoff: () => void;
}

/** A card's "…" and right-click menu (macOS `FeedAccountMenu`), gated as its buttons are. */
export function cardMenu(a: FeedAccount, on: CardMenuHandlers): MenuSection[] {
  const fail = (e: unknown) => store.fail(e, "That didn't work");
  const items: MenuItem[] = [];
  if (switchLabel(a)) items.push({ label: "Switch", disabled: !!store.busy, onpick: () => switchTo(a).catch(fail) });
  if (canRun(a)) items.push({ label: "Run…", disabled: !a.signedIn, onpick: () => runInFolder(a).catch(fail) });
  if (offersSignIn(a)) items.push({ label: a.signedIn ? "Sign in again…" : "Sign in…", onpick: () => signIn(a).catch(fail) });
  if (a.provider === "codex" && a.signedIn && codexOf(a)) items.push({ label: "Continue a Session Here…", onpick: on.handoff });
  if (canRename(a)) items.push({ label: "Rename…", onpick: on.rename });
  items.push({ label: "Show Details", onpick: on.details });
  return [
    { heading: null, items },
    { heading: null, items: [{ label: "Remove…", danger: true, disabled: !!store.busy, onpick: () => remove(a).catch(fail) }] },
  ];
}

/** Providers HaryX can open in a terminal as an account (offered signed in only). */
export function canRun(a: FeedAccount): boolean {
  return ["codex", "gemini", "antigravity"].includes(a.provider);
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
  if (isSwapProvider(a.provider)) return swap.switchTo(a.provider, a);
  if (await runGeneric(`Switching to ${a.label}`, [...base(a.provider), "switch", String(a.num), "--json"], a.provider)) {
    store.flash(`${feed.provider(a.provider)?.name ?? a.provider} now uses ${a.label}`);
  }
}

export async function signIn(a: FeedAccount): Promise<void> {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return codex.signIn(c);
  const g = a.provider === "antigravity" ? agyOf(a) : null;
  if (g) return antigravity.signIn(g);
  if (isSwapProvider(a.provider)) return swap.signIn(a.provider, a);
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
  if (isSwapProvider(a.provider)) return swap.rename(a.provider, a, alias);
  return runGeneric("Renaming", aliasArgs(a.num, alias, base(a.provider)), a.provider);
}

export async function remove(a: FeedAccount): Promise<void> {
  const c = a.provider === "codex" ? codexOf(a) : null;
  if (c) return codex.remove(c);
  const g = a.provider === "gemini" ? geminiOf(a) : null;
  if (g) return gemini.remove(g);
  const x = a.provider === "antigravity" ? agyOf(a) : null;
  if (x) return antigravity.remove(x);
  if (isSwapProvider(a.provider)) return swap.remove(a.provider, a);
  const ok = await ask("HaryX forgets this account.", { title: `Remove ${a.label}?`, kind: "warning", okLabel: "Remove", cancelLabel: "Cancel" });
  if (ok && (await runGeneric("Removing", [...base(a.provider), "remove", String(a.num), "--json"], a.provider))) {
    store.flash(`Removed ${a.label}`);
  }
}
