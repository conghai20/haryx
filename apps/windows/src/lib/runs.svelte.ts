// What the dashboard and flyout do when a run in its own window finished well: an install
// re-checks its tool the way the Check Again buttons do, so the "not installed" banner goes without
// a click; an Antigravity sign-in says so and reloads the Antigravity accounts. Both windows poll the
// provider feed, and the Codex accounts follow the backend's repairs.

import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { antigravity } from "./antigravity.svelte";
import { codex } from "./codex.svelte";
import { feed } from "./feed.svelte";
import { gemini } from "./gemini.svelte";
import { isInstallTool } from "./install";
import { store } from "./store.svelte";
import type { InstallTool } from "./types";

/** The check each tool's Check Again button runs. */
export function recheck(tool: InstallTool): Promise<void> {
  switch (tool) {
    case "claude":
      return store.checkClaudeSetup();
    case "gemini":
      return gemini.checkDoctor();
    case "antigravity":
      return antigravity.checkDoctor();
  }
}

/** Follow `installed`, `antigravity-signed-in` and the backend's Codex poll, and poll the feed.
 *  Resolves to the unlisten. */
export async function watchRuns(): Promise<UnlistenFn> {
  const stop = feed.start();
  const offs = await Promise.all([
    listen<unknown>("installed", (e) => {
      if (isInstallTool(e.payload)) void recheck(e.payload);
    }),
    listen<string>("antigravity-signed-in", (e) => {
      store.flash(e.payload);
      void antigravity.load();
    }),
    codex.follow(),
  ]);
  return () => {
    stop();
    offs.forEach((off) => off());
  };
}
