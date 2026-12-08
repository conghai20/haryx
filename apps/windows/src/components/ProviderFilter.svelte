<script lang="ts">
  // The filter row atop Accounts, Usage and Sessions: All, then each shown provider (logo, name,
  // count), Claude included. One choice shared by the three pages and kept on this PC; hidden while
  // only one provider shows.
  import { logoOf, providerName } from "../lib/feed";
  import { feed } from "../lib/feed.svelte";
  import { store } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";

  const count = (id: string) => (id === "claude" ? store.accounts.length : feed.accounts(id).length);
  let ids = $derived(feed.shown);
</script>

{#if ids.length > 1}
  <div class="filter" role="group" aria-label="Show providers" title="One filter for Accounts, Usage and Sessions">
    {#each ["all", ...ids] as id (id)}
      <button class="seg" class:on={feed.current === id} aria-pressed={feed.current === id} onclick={() => feed.setFilter(id)}>
        {#if id === "all"}All{:else}
          <Icon name={logoOf(id)} size={13} /><span>{providerName(id, feed.feed)}</span><span class="n">{count(id)}</span>
        {/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .filter {
    grid-column: 1 / -1;
    display: inline-flex;
    align-self: start;
    justify-self: start;
    flex-wrap: wrap;
    gap: 2px;
    padding: 2px;
    border-radius: 7px;
    background: var(--fill);
    margin-bottom: 4px;
  }
  .seg {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 5px;
    font-size: 12px;
    font-weight: 500;
    color: var(--label-2);
    background: transparent;
  }
  .seg:hover:not(.on) {
    color: var(--label);
  }
  /* A neutral raised fill: cyan is for live state. */
  .seg.on {
    color: var(--label);
    background: var(--fill-strong);
    font-weight: 600;
  }
  .n {
    color: var(--label-2);
    font-variant-numeric: tabular-nums;
  }
</style>
