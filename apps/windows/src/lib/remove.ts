// "Remove …?", asked the same way for every tool: from this PC, or from every machine that syncs.

import { ask, message } from "@tauri-apps/plugin-dialog";
import { haryxAccount } from "./haryx.svelte";
import { store } from "./store.svelte";

export const REMOVE_EVERYWHERE = "Remove from all machines";
/** The same words as the macOS app (`RemovalText.everywhere`). */
export const EVERYWHERE_NOTE = "All machines: your other machines remove it when they next sync.";

/** The flags to add to the CLI's `remove`, or null when the person cancelled. */
export async function askRemove(name: string, detail: string, syncs = true): Promise<string[] | null> {
  const title = `Remove ${name}?`;
  if (!syncs || !haryxAccount.unlocked || haryxAccount.syncConsent === false || store.prefs?.syncEnabled === false) {
    return (await ask(detail, { title, kind: "warning", okLabel: "Remove", cancelLabel: "Cancel" })) ? [] : null;
  }
  const here = "Remove from this PC";
  const pressed = await message(`${detail}\n\n${EVERYWHERE_NOTE}`, {
    title,
    kind: "warning",
    buttons: { yes: here, no: REMOVE_EVERYWHERE, cancel: "Cancel" },
  });
  if (pressed === REMOVE_EVERYWHERE) return ["--everywhere"];
  return pressed === here ? [] : null;
}
