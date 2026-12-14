// The Second brain page's Connections group: words for Notion (kept in step with the whole vault)
// and Excalidraw+ (with excalidraw/), each run by one machine. Same strings as macOS (HaryXCore/BrainConnections.swift).

import { lastSyncText, type BrainConnection, type BrainService, type BrainStatus } from "./brain";

export const SERVICES: readonly BrainService[] = ["notion", "excalidraw"];

export const SERVICE = {
  notion: {
    label: "Notion",
    area: "your vault",
    mergeHint:
      "Your vault and the Notion page come together on the first sync: every note appears in both. A note with the same name on both sides keeps both copies. HaryX's own folders (attachments, drawings, excalidraw) and drawings stay in the vault only.",
    tokenName: "Integration token",
    tokenUrl: "https://www.notion.so/profile/integrations",
    tokenHint:
      "Create an internal integration with Read, Update and Insert content, then share the root page with it (••• → Connections).",
  },
  excalidraw: {
    label: "Excalidraw+",
    area: "excalidraw/",
    mergeHint: "The workspace and the vault's excalidraw/ folder come together on the first sync. A drawing with the same name on both sides keeps both copies.",
    tokenName: "API key",
    tokenUrl: "https://app.excalidraw.com",
    tokenHint: "Workspace settings › API keys in Excalidraw+ (a paid plan). A personal key also reaches your private collection.",
  },
} as const;

/** The runner has not synced for a day: the other machines offer to take over. */
export const STALE_RUNNER_MS = 24 * 3600_000;

/** "Synced 2 min ago · 412 notes", "Importing · 120 notes so far", "Runs on mac-mini · 3 notes", "Not connected". */
export function connectionLine(c: BrainConnection, service: BrainService, now: number): string {
  if (!c.connected) return "Not connected";
  const unit = service === "notion" ? "note" : "drawing";
  const count = `${c.pages} ${unit}${c.pages === 1 ? "" : "s"}`;
  switch (c.state) {
    case "waiting":
      return `Runs on ${c.machine ?? "another machine"} · ${count}`;
    case "importing":
      return `Importing · ${count} so far`;
    case "error":
      return c.error ?? "Sync failed";
    default:
      return c.lastSyncAt ? `Synced ${lastSyncText(c.lastSyncAt, now)} · ${count}` : `Not synced yet · ${count}`;
  }
}

export function runnerStale(c: BrainConnection, now: number): boolean {
  if (!c.connected || c.runsHere) return false;
  if (!c.lastSyncAt) return true;
  return now - Date.parse(c.lastSyncAt) > STALE_RUNNER_MS;
}

export function pullOnlyLine(c: BrainConnection): string | null {
  const n = c.pullOnly.length;
  if (n === 0) return null;
  return `${n} note${n === 1 ? " is" : "s are"} only copied from Notion (it holds content Markdown cannot).`;
}

/** `https://excalidraw.com/#json=<id>,<key>`. */
export function isShareLink(link: string): boolean {
  return /^https:\/\/excalidraw\.com\/#json=[A-Za-z0-9_-]+,[A-Za-z0-9_-]+$/.test(link.trim());
}

export function connections(s: BrainStatus): [BrainService, BrainConnection][] {
  return SERVICES.map((svc) => [svc, s.connections[svc]]);
}
