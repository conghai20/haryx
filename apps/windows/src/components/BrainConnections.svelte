<script lang="ts">
  // The Second brain page's Connections group: Notion (the whole vault) and Excalidraw+ (excalidraw/),
  // each kept in step by one machine, and Import Excalidraw link. Same layout, order and words as macOS
  // (SecondBrainConnections.swift).
  import { brain } from "../lib/brain.svelte";
  import type { BrainService, BrainStatus } from "../lib/brain";
  import { SERVICE, connectionLine, connections, pullOnlyLine, runnerStale } from "../lib/brainConnections";
  import Setting from "./Setting.svelte";
  import BrainConnectDialog from "./BrainConnectDialog.svelte";

  let { status, now }: { status: BrainStatus; now: number } = $props();

  let connecting = $state<BrainService | null>(null);
  let importing = $state(false);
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
      <button disabled={!!brain.busy} onclick={() => brain.run(`Disconnecting ${words.label}`, { action: "disconnectService", service })}>Disconnect</button>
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
<div class="setting-actions">
  <button disabled={!!brain.busy} onclick={() => (importing = true)}>Import Excalidraw link…</button>
  <span class="caption secondary">A drawing from excalidraw.com, saved in drawings/.</span>
</div>

{#if connecting}
  <BrainConnectDialog service={connecting} onclose={() => (connecting = null)} />
{/if}
{#if importing}
  <BrainConnectDialog service={null} onclose={() => (importing = false)} />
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
