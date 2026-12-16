// Each provider's ways to add an account and their words, as macOS `ProviderAddActions`. Pure, so the
// tests read it; addActions.ts gives each one its action.

import { PROVIDERS } from "./feed";

/** An add that opens a dialog on Accounts (`feed.addRequest`). */
export type DialogRequest = "codex-key" | "gemini-key" | "gemini-vertex" | "antigravity" | "grok-key";
/** Anything Accounts opens for an add: a provider dialog or Claude's setup-token dialog. */
export type AddRequest = DialogRequest | "claude-token";
/** One add action: what Accounts opens, or what runs on the spot (a sign-in, an import). */
export type AddAction = AddRequest | "claude-sign-in" | "claude-current" | "codex-chatgpt" | "codex-device" | "codex-import" | "grok-sign-in" | "copilot-sign-in" | "zed-sign-in" | "kiro-sign-in";

export interface AddEntry {
  action: AddAction;
  label: string;
}

/** Every provider's add actions, in menu order, with the same labels on both apps. */
export const ADD_ACTIONS: Readonly<Record<string, readonly AddEntry[]>> = {
  claude: [
    { action: "claude-sign-in", label: "Sign In New Account…" },
    { action: "claude-current", label: "Add Current Claude Login…" },
    { action: "claude-token", label: "Add Setup Token or API Key…" },
  ],
  gemini: [
    { action: "gemini-key", label: "Add Gemini API Key…" },
    { action: "gemini-vertex", label: "Add Vertex Project…" },
  ],
  antigravity: [{ action: "antigravity", label: "Add Google Account…" }],
  codex: [
    { action: "codex-chatgpt", label: "Sign In with ChatGPT…" },
    { action: "codex-device", label: "Sign In with a Device Code…" },
    { action: "codex-key", label: "Add OpenAI API Key…" },
    { action: "codex-import", label: "Save Codex's Current Sign-In" },
  ],
  grok: [
    { action: "grok-sign-in", label: "Sign In to Grok…" },
    { action: "grok-key", label: "Add xAI API Key…" },
  ],
  copilot: [{ action: "copilot-sign-in", label: "Sign In to GitHub Copilot…" }],
  zed: [{ action: "zed-sign-in", label: "Sign In to Zed…" }],
  kiro: [{ action: "kiro-sign-in", label: "Sign In to Kiro…" }],
};

/** The providers the page's Add Account menu lists, in provider order: every one not hidden in Preferences. */
export function addProviders(hidden: readonly string[]): string[] {
  return PROVIDERS.map((p) => p.id).filter((id) => !hidden.includes(id) && (ADD_ACTIONS[id]?.length ?? 0) > 0);
}

const ADD_REQUESTS: readonly AddRequest[] = ["claude-token", "codex-key", "gemini-key", "gemini-vertex", "antigravity", "grok-key"];
const ROUTE_PREFIX = "add-";

/** The dashboard route that opens `request` on Accounts (the flyout's ＋ opens dialogs there). */
export function addRoute(request: AddRequest): string {
  return `${ROUTE_PREFIX}${request}`;
}

/** The add a dashboard route asks for; null for a pane or anything else. */
export function parseAddRoute(route: string | null): AddRequest | null {
  if (!route?.startsWith(ROUTE_PREFIX)) return null;
  const request = route.slice(ROUTE_PREFIX.length);
  return ADD_REQUESTS.find((r) => r === request) ?? null;
}
