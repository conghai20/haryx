<script lang="ts">
  // The tray flyout's Second brain row (macOS: the menu bar panel's), only once it is set up here:
  // the state in words, Open in Obsidian, and Sync now. Read when the flyout opens and every 30 s
  // while it shows.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { flyoutStateText, obsidianButton } from "../lib/brain";
  import { store } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";

  onMount(() => {
    const stop = brain.watch();
    const shown = listen("flyout-shown", () => void brain.load());
    return () => {
      stop();
      void shown.then((off) => off());
    };
  });

  let s = $derived(brain.status);
  let warn = $derived(s?.state === "conflict" || s?.state === "error");
</script>

{#if s?.configured}
  <div class="brain-row">
    <button class="plain name" class:warn-text={warn} title="Open Second brain" onclick={() => api.openDashboard("secondBrain")}>
      <Icon name={s.state === "conflict" ? "warning" : "brain"} size={14} />
      <span class="truncate" class:warn-text={warn}>{flyoutStateText(s, store.now)}</span>
    </button>
    <button class="mini" disabled={!!brain.busy} onclick={brain.open}>{obsidianButton(s.obsidian)}</button>
    <button
      class="plain"
      title={brain.busy === "Syncing" ? "Syncing…" : "Sync now"}
      aria-label="Sync now"
      disabled={!!brain.busy || s.state === "syncing"}
      onclick={brain.sync}
    ><Icon name="refresh" size={14} spinning={brain.busy === "Syncing" || s.state === "syncing"} /></button>
  </div>
{/if}

<style>
  .brain-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 6px;
    padding: 4px 0 0 8px;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 4px 0;
    text-align: left;
    font-size: 12px;
  }
  .warn-text {
    color: var(--amber-text);
  }
</style>
