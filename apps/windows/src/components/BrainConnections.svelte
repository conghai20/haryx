<script lang="ts">
  // The Second brain page's Connections group: Notion, kept in step with the whole vault by one
  // machine. Same layout, order and words as macOS
  // (SecondBrainConnections.swift).
  import { brain } from "../lib/brain.svelte";
  import type { BrainService, BrainStatus } from "../lib/brain";
  import { SERVICE, connectionLine, connections, pullOnlyLine, runnerStale } from "../lib/brainConnections";
  import { ask } from "@tauri-apps/plugin-dialog";
  import Setting from "./Setting.svelte";
  import BrainConnectDialog from "./BrainConnectDialog.svelte";

  let { status, now }: { status: BrainStatus; now: number } = $props();

  let connecting = $state<BrainService | null>(null);

  async function disconnect(service: BrainService) {
    const words = SERVICE[service];
    const sure = await ask(words.disconnectMessage, {
      title: `Disconnect ${words.label}?`,
      kind: "warning",
      okLabel: "Disconnect",
      cancelLabel: "Cancel",
    });
    if (sure) void brain.run(`Disconnecting ${words.label}`, { action: "disconnectService", service });
  }
</script>

{#each connections(status) as [service, c] (service)}
  {@const words = SERVICE[service]}
  <Setting label={c.root ? `${words.label} · ${c.root}` : words.label} caption={connectionLine(c, service, now)}>
    {#if c.connected}
      {#if !c.runsHere}
        <button disabled={!!brain.busy} onclick={() => brain.run(`Running ${words.label} here`, { action: "runHere", service })}>Run on this PC</button>
      {:else if !c.hasToken}
        <button disabled={!!brain.busy} onclick={() => (connecting = service)}>Add {words.tokenName.toLowerCase()}…</button>
      {/if}
      <button class="destructive" disabled={!!brain.busy} onclick={() => disconnect(service)}>Disconnect…</button>
    {:else}
      <button disabled={!!brain.busy} onclick={() => (connecting = service)}>Connect {words.label}…</button>
    {/if}
  </Setting>
  {#if runnerStale(c, now)}
    <p class="caption error-text">
      {c.machine ?? "The other machine"} hasn't synced {words.label} for a day. Run it on this PC to keep {words.area} in step.
    </p>
  {/if}
  {#if pullOnlyLine(c)}
    <details class="caption pull-only">
      <summary>{pullOnlyLine(c)}</summary>
      <ul>{#each c.pullOnly as note (note)}<li class="mono">{note}</li>{/each}</ul>
    </details>
  {/if}
{/each}

{#if connecting}
  <BrainConnectDialog service={connecting} onclose={() => (connecting = null)} />
{/if}

<style>
  .pull-only {
    padding: 0 0 8px;
  }
  .pull-only ul {
    margin: 4px 0 0;
    padding-left: 18px;
  }
  .error-text {
    color: var(--red-text);
    margin: 0 0 8px;
  }
</style>
