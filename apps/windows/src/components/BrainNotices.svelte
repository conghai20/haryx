<script lang="ts">
  // Above Second brain's rows: the notes in conflict (each with Show folder and Open in Obsidian),
  // then the last sync's error with the one button that fixes it, then the files the sync left out.
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import {
    allSkippedFiles,
    conflictTitle,
    errorFix,
    errorHeadline,
    failedCaption,
    skippedName,
    skippedReason,
    type BrainStatus,
  } from "../lib/brain";
  import { store } from "../lib/store.svelte";
  import BrainSignIn from "./BrainSignIn.svelte";

  let { status }: { status: BrainStatus } = $props();

  let fix = $derived(status.error ? errorFix(status.error.kind) : null);
  let skipped = $derived(allSkippedFiles(status));
</script>

{#if status.conflicts.length > 0}
  <div class="banner warn" role="status">
    <p class="title amber">{conflictTitle(status, store.now)}</p>
    <p class="secondary measure">
      Each note keeps both versions between lines starting with <code>&lt;&lt;&lt;&lt;&lt;&lt;&lt;</code> and
      <code>&gt;&gt;&gt;&gt;&gt;&gt;&gt;</code>. Keep what you want and delete the marker lines. Nothing is lost: your
      other edits wait here and go out with the fix.
    </p>
    <ul>
      {#each status.conflicts as note (note)}
        <li>
          <span class="note truncate" title={note}>{note}</span>
          <button onclick={() => brain.reveal(note)}>Show folder</button>
          <!-- A note link only opens in a vault Obsidian already knows; otherwise "file not found". -->
          {#if status.obsidian === "registered"}<button onclick={() => brain.openNote(note)}>Open in Obsidian</button>{/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if status.error && fix}
  <div class="banner error" role="alert">
    <p class="title">{errorHeadline(status.error.kind)}</p>
    {#if failedCaption(status.failedSyncs)}<p class="caption secondary">{failedCaption(status.failedSyncs)}</p>{/if}
    <details>
      <summary class="caption">Details</summary>
      <pre class="caption">{status.error.message}</pre>
    </details>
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

{#if skipped.length > 0}
  <div class="banner warn" role="status">
    <p class="title amber">Left out of the sync · everything else syncs</p>
    <ul>
      {#each skipped as file (file.path)}
        <li>
          <span class="skipped">
            <span class="note truncate" title={file.path}>{skippedName(file)}</span>
            <span class="caption secondary">{skippedReason(file.reason)}</span>
          </span>
          {#if file.reason !== "notion-link"}<button onclick={() => brain.reveal(file.path)}>Show folder</button>{/if}
        </li>
      {/each}
    </ul>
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
  .skipped {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .banner.warn {
    background: color-mix(in srgb, var(--amber) 14%, transparent);
  }
  p {
    margin: 0;
  }
  .measure {
    max-width: 640px;
  }
  .title {
    font-weight: 600;
  }
  .amber {
    color: var(--amber-text);
  }
  code,
  pre {
    font-family: var(--font-mono);
  }
  pre {
    margin: 6px 0 0;
    white-space: pre-wrap;
    user-select: text;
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
