// Each provider's add actions as menu items (labels: addMenu.ts), for its section's ＋, the Accounts
// header's Add Account menu and the flyout's ＋. A dialog opens on Accounts: here through
// `feed.addRequest` / `store.addTokenRequested`; the flyout passes `open` to route it to the dashboard.

import type { MenuItem, MenuSection } from "../components/MenuButton.svelte";
import { actions } from "./actions";
import { ADD_ACTIONS, addProviders, type AddAction, type AddRequest } from "./addMenu";
import { codex } from "./codex.svelte";
import { feed } from "./feed.svelte";
import { providerName } from "./feed";
import { store } from "./store.svelte";
import { swap } from "./swap.svelte";

/** Opens an add's dialog on this page (Accounts). */
function openHere(request: AddRequest): void {
  if (request === "claude-token") store.addTokenRequested = true;
  else feed.addRequest = request;
}

function run(action: AddAction, open: (request: AddRequest) => unknown): unknown {
  switch (action) {
    case "claude-sign-in":
      return actions.signIn(null);
    case "claude-current":
      return actions.addCurrent();
    case "codex-chatgpt":
      return codex.signIn();
    case "codex-device":
      return codex.signIn(null, true);
    case "codex-import":
      return codex.importCurrent();
    case "grok-sign-in":
      return swap.signIn("grok");
    case "copilot-sign-in":
      return swap.signIn("copilot");
    case "zed-sign-in":
      return swap.signIn("zed");
    case "kiro-sign-in":
      return swap.signIn("kiro");
    default:
      return open(action);
  }
}

export function addItems(id: string, open: (request: AddRequest) => unknown = openHere): MenuItem[] {
  return (ADD_ACTIONS[id] ?? []).map((e) => ({ label: e.label, onpick: () => run(e.action, open) }));
}

/** Every shown provider's add actions under its name: the page header's one Add Account menu. */
export function addMenu(): MenuSection[] {
  return addProviders(feed.hidden).map((id) => ({ heading: providerName(id), items: addItems(id) }));
}
