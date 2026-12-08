<script lang="ts">
  // A provider's section header on Accounts, Usage, Sessions and Auto-switch (macOS
  // ProviderSectionHeader): its 16px logo, name in headline, account count in secondary, a spinner
  // while it is read, and at the trailing edge its auto-switch state and, on Accounts, its ＋ menu.
  // Folded, it sums up its accounts ("1 at limit · 2 near limit"). A failed read is one secondary
  // caption line, and only here.
  import { addItems } from "../lib/addActions";
  import { foldedSummary, logoOf, providerName, tightestWindow } from "../lib/feed";
  import { feed } from "../lib/feed.svelte";
  import { store } from "../lib/store.svelte";
  import AutoSwitchState from "./AutoSwitchState.svelte";
  import Icon from "./Icon.svelte";
  import MenuButton from "./MenuButton.svelte";

  let { id, collapsible = false, showsAdd = false }: { id: string; collapsible?: boolean; showsAdd?: boolean } = $props();
  let open = $derived(!(collapsible && feed.collapsed.includes(id)));
  let name = $derived(providerName(id, feed.feed));

  let count = $derived(id === "claude" ? store.accounts.length : feed.accounts(id).length);
  let error = $derived(feed.provider(id)?.error ?? null);
  let loading = $derived(id === "claude" ? store.refreshing : feed.isLoading(id));
  /** Each account's tightest window, % used. */
  let pcts = $derived(
    id === "claude"
      ? store.accounts.map((a) => Math.max(a.usage?.fiveHour?.pct ?? -1, a.usage?.sevenDay?.pct ?? -1))
      : feed.accounts(id).map((a) => tightestWindow(a.windows)?.pct),
  );
  let summary = $derived(open ? null : foldedSummary(pcts));
  let items = $derived(showsAdd ? addItems(id) : []);
</script>

<header class="provider-head">
  {#if collapsible}
    <button class="plain fold" aria-expanded={open} aria-label="{name}, {count} accounts" onclick={() => feed.toggleCollapsed(id)}>
      <span class="chevron" class:open><Icon name="chevronRight" size={12} /></span>
      {@render title()}
    </button>
  {:else}
    {@render title()}
  {/if}
  {#if summary}<span class="caption secondary summary">{summary}</span>{/if}
  {#if loading}<span class="spinner" role="status" aria-label="Reading {name}"><Icon name="refresh" size={12} spinning /></span>{/if}
  <span class="trailing">
    <AutoSwitchState {id} />
    {#if items.length}
      <MenuButton plain ariaLabel="Add a {name} account" title="Add a {name} account" sections={[{ heading: null, items }]}>
        <Icon name="plus" size={14} />
      </MenuButton>
    {/if}
  </span>
</header>
{#if error}<p class="caption secondary error truncate" title={error}>{error}</p>{/if}

{#snippet title()}
  <span class="logo"><Icon name={logoOf(id)} size={16} /></span>
  <h2 id="provider-{id}">{name}</h2>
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
  .logo,
  .spinner {
    display: inline-flex;
    color: var(--label-2);
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .count,
  .summary {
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
