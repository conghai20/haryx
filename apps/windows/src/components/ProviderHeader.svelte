<script lang="ts">
  // A provider's section header on Accounts, Usage, Sessions and Auto-switch: its 16px logo, name in
  // headline, account count in secondary, and at the trailing edge `trailing` (its auto-switch state,
  // and on Accounts its Add menu). A provider whose read failed keeps its header, with the error as
  // one secondary caption line.
  import type { Snippet } from "svelte";
  import { logoOf, providerName } from "../lib/feed";
  import { feed } from "../lib/feed.svelte";
  import { store } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";

  let { id, trailing, collapsible = false }: { id: string; trailing?: Snippet; collapsible?: boolean } = $props();
  let open = $derived(!feed.collapsed.includes(id));

  let count = $derived(id === "claude" ? store.accounts.length : feed.accounts(id).length);
  let error = $derived(feed.provider(id)?.error ?? null);
</script>

<header class="provider-head">
  {#if collapsible}
    <button class="plain fold" aria-expanded={open} onclick={() => feed.toggleCollapsed(id)}>
      <span class="chevron" class:open><Icon name="chevronRight" size={12} /></span>
      {@render title()}
    </button>
  {:else}
    {@render title()}
  {/if}
  <span class="trailing">{#if trailing}{@render trailing()}{/if}</span>
</header>
{#if error}<p class="caption secondary error">{error}</p>{/if}

{#snippet title()}
  <span class="logo"><Icon name={logoOf(id)} size={16} /></span>
  <h2 id="provider-{id}">{providerName(id, feed.feed)}</h2>
  <span class="secondary count">{count}</span>
{/snippet}

<style>
  .provider-head {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 0 0;
  }
  .fold {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 2px 4px 2px 0;
    font: inherit;
  }
  .chevron {
    display: inline-flex;
    color: var(--label-2);
    transition: transform 120ms ease;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
  .logo {
    display: inline-flex;
    color: var(--label-2);
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .count {
    font-variant-numeric: tabular-nums;
  }
  .trailing {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .error {
    grid-column: 1 / -1;
    margin: 0;
  }
</style>
