// Each provider's ways to add an account, for its section's Add menu and the Accounts header's
// Add Account menu. Dialogs open on the Accounts page (`feed.addRequest`, `store.addTokenRequested`).

import type { MenuItem, MenuSection } from "../components/MenuButton.svelte";
import { actions } from "./actions";
import { codex } from "./codex.svelte";
import { feed } from "./feed.svelte";
import { providerName } from "./feed";
import { store } from "./store.svelte";

export function addItems(id: string): MenuItem[] {
  switch (id) {
    case "claude":
      return [
        { label: "Add Current Login", onpick: () => actions.addCurrent() },
        { label: "Sign In New Account…", onpick: () => actions.signIn(null) },
        { label: "Add Setup Token…", onpick: () => (store.addTokenRequested = true) },
      ];
    case "gemini":
      return [
        { label: "Add API Key…", onpick: () => (feed.addRequest = "gemini-key") },
        { label: "Add Vertex Project…", onpick: () => (feed.addRequest = "gemini-vertex") },
      ];
    case "antigravity":
      return [{ label: "Add Google Account…", onpick: () => (feed.addRequest = "antigravity") }];
    case "codex":
      return [
        { label: "Add ChatGPT Account…", onpick: () => codex.signIn() },
        { label: "Sign In with a Device Code…", onpick: () => codex.signIn(null, true) },
        { label: "Add API Key…", onpick: () => (feed.addRequest = "codex-key") },
        { label: "Save Current Sign-In", onpick: () => codex.importCurrent() },
      ];
    default:
      return [];
  }
}

/** Every provider's add actions under its name: the page header's one Add Account menu. */
export function addMenu(): MenuSection[] {
  return ["claude", "gemini", "antigravity", "codex"]
    .filter((id) => !feed.hidden.includes(id))
    .map((id) => ({ heading: providerName(id), items: addItems(id) }));
}
