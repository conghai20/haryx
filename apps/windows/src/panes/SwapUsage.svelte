<script lang="ts">
  // Grok's and Copilot's usage: per account its mascot and name, then each window's bar (Grok's
  // monthly credits, Copilot's monthly premium requests), or why there is none.
  import * as act from "../lib/accountActions";
  import { feed } from "../lib/feed.svelte";
  import { feedStatus } from "../lib/feedCard";
  import Mascot from "../components/Mascot.svelte";
  import UsageBar from "../components/UsageBar.svelte";

  let { id }: { id: string } = $props();

  let accounts = $derived(feed.accounts(id));
</script>

{#if accounts.length === 0}
  <p class="secondary">No accounts yet.</p>
{/if}
{#each accounts as a (a.id)}
  <div class="account">
    <div class="who">
      <Mascot seed={act.seedOf(a)} mood={act.moodOf(a)} provider={id} size={18} />
      <strong class="truncate">{a.label}</strong>
      {#if a.active}<span class="caption secondary">In use</span>{/if}
    </div>
    {#if a.windows.length === 0}
      <p class="secondary">{feedStatus(a, null)?.text ?? "No reading yet"}</p>
    {/if}
    {#each a.windows as w (w.label)}<UsageBar window={w} off={a.disabled} />{/each}
  </div>
{/each}

<style>
  .account {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: 640px;
  }
  .account + .account {
    margin-top: 12px;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  p {
    margin: 0;
  }
</style>
