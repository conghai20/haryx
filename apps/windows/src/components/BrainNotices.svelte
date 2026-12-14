<script lang="ts">
  // Above Second brain's rows: the notes in conflict (each with Show folder and Open in Obsidian),
  // then the last sync's error with the one button that fixes it.
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { errorFix, type BrainStatus } from "../lib/brain";
  import BrainSignIn from "./BrainSignIn.svelte";

  let { status }: { status: BrainStatus } = $props();

  let fix = $derived(status.error ? errorFix(status.error.kind) : null);
</script>

{#if status.conflicts.length > 0}
  <div class="banner warn" role="status">
    <p>These notes changed here and on another machine. Remove the conflict markers; your other edits are kept and go out with the fix.</p>
    <ul>
      {#each status.conflicts as note (note)}
        <li>
          <span class="note truncate" title={note}>{note}</span>
          <button onclick={() => brain.reveal(note)}>Show folder</button>
          <button onclick={() => brain.openNote(note)}>Open in Obsidian</button>
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if status.error && fix}
  <div class="banner error" role="alert">
    <p>{status.error.message}</p>
    {#if fix.kind === "signIn"}
      <BrainSignIn />
    {:else if fix.kind === "link"}
      {@const url = fix.url}
      <button onclick={() => api.openLink(url).catch((e) => (brain.error = String(e)))}>{fix.label}</button>
    {:else}
      <button disabled={!!brain.busy || status.state === "syncing"} onclick={brain.sync}>Sync now</button>
    {/if}
  </div>
{/if}

<style>
  .banner {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin-bottom: 12px;
  }
  .banner.warn {
    background: color-mix(in srgb, var(--amber) 14%, transparent);
  }
  p {
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .note {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
  }
</style>
