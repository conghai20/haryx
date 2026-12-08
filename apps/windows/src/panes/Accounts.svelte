<script lang="ts">
  // AI › Accounts for every provider: the filter row, then one section per shown provider with
  // accounts, in provider order (Claude, Gemini, Antigravity, Codex). Each section has its header
  // (logo, name, count, auto-switch state, Add menu); Claude's is its full page as before, the others
  // the same cards, the account in use first, then by number. Any card opens the details panel.
  import { flushSync, onMount } from "svelte";
  import { addItems } from "../lib/addActions";
  import { antigravity } from "../lib/antigravity.svelte";
  import { codex } from "../lib/codex.svelte";
  import { feed } from "../lib/feed.svelte";
  import { gemini } from "../lib/gemini.svelte";
  import { openPane } from "../lib/nav";
  import { store } from "../lib/store.svelte";
  import type { Account } from "../lib/types";
  import AddTokenDialog from "../components/AddTokenDialog.svelte";
  import AntigravityAddDialog from "../components/AntigravityAddDialog.svelte";
  import CodexDialog from "../components/CodexDialog.svelte";
  import GeminiAddDialog from "../components/GeminiAddDialog.svelte";
  import Icon from "../components/Icon.svelte";
  import MenuButton from "../components/MenuButton.svelte";
  import ProviderCard from "../components/ProviderCard.svelte";
  import ProviderFilter from "../components/ProviderFilter.svelte";
  import ProviderHeader from "../components/ProviderHeader.svelte";
  import ProviderNotices from "../components/ProviderNotices.svelte";
  import ClaudeAccounts from "./ClaudeAccounts.svelte";
  import Inspector from "./AccountInspector.svelte";
  import ProviderInspector from "./ProviderInspector.svelte";

  /** The account in the details panel. */
  let selection = $state<{ provider: string; num: number } | null>(null);
  /** The Claude account the token dialog replaces, keeping its settings. */
  let replacing = $state<Account | null>(null);

  let claudeSelected = $derived(selection?.provider === "claude" ? (store.accounts.find((a) => a.number === selection?.num) ?? null) : null);
  let otherSelected = $derived(
    selection && selection.provider !== "claude" ? (feed.accounts(selection.provider).find((a) => a.num === selection?.num) ?? null) : null,
  );
  /** Claude shows even with no accounts, so its empty state can offer the first one. */
  let sections = $derived(
    (feed.shown.includes("claude") || feed.hidden.includes("claude") ? feed.shown : ["claude", ...feed.shown]).filter((id) => feed.passes(id)),
  );

  /**
   * Opens the details panel, or closes it with null. Through a view transition, so the cards move
   * with the panel instead of jumping; instant under Reduce Motion or without view transitions.
   */
  function show(next: { provider: string; num: number } | null) {
    if (next?.provider === selection?.provider && next?.num === selection?.num) return;
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduce || typeof document.startViewTransition !== "function") {
      selection = next;
      return;
    }
    document.startViewTransition(() => flushSync(() => (selection = next)));
  }

  /** Elements a click may land on without closing the details panel. */
  const KEEPS_SELECTION = ".card, aside, button, select, input, label, a, [role='menu'], dialog";

  function closeOnEmptyClick(e: MouseEvent) {
    if (e.target instanceof Element && e.target.closest(KEEPS_SELECTION)) return;
    show(null);
  }

  const ordered = (id: string) => {
    const list = feed.accounts(id);
    return [...list.filter((a) => a.active), ...list.filter((a) => !a.active).sort((a, b) => a.num - b.num)];
  };

  onMount(() => {
    void codex.checkDoctor();
    void codex.checkRepair();
    void gemini.checkDoctor();
    void antigravity.checkDoctor();
  });
</script>

{#snippet autoState(id: string)}
  {@const on = id === "claude" ? store.autoRunning : id === "codex" ? codex.autoSwitch : id === "antigravity" ? antigravity.autoSwitch : null}
  {#if on != null}
    <button class="plain caption auto" class:on title="Open Auto-switch" onclick={() => openPane("auto")}>
      {#if on}<span class="dot"></span>{/if}{id === "antigravity" ? "Run picks most quota" : "Auto-switch"}
      {on ? "on" : "off"}
    </button>
  {/if}
{/snippet}

<!-- A click on empty space (not on a card, a control or the details panel) closes the details
     panel; keyboard users have its close button. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="layout" class:with-inspector={claudeSelected || otherSelected} onclick={closeOnEmptyClick}>
  <div class="sections">
    <ProviderFilter />
    {#each sections as id (id)}
      <section class="provider" aria-labelledby="provider-{id}">
        <ProviderHeader {id} collapsible>
          {#snippet trailing()}
            {@render autoState(id)}
            {#if addItems(id).length}
              <MenuButton plain ariaLabel="Add a {id} account" title="Add an account" sections={[{ heading: null, items: addItems(id) }]}>
                <Icon name="plus" size={14} />Add
              </MenuButton>
            {/if}
          {/snippet}
        </ProviderHeader>
        {#if feed.collapsed.includes(id)}
          <!-- Folded: the header alone. -->
        {:else if id === "claude"}
          <ClaudeAccounts selected={selection?.provider === "claude" ? selection.num : null} onselect={(n) => show(n == null ? null : { provider: "claude", num: n })} />
        {:else}
          <div class="cards">
            <ProviderNotices {id} />
            {#each ordered(id) as a (a.id)}
              <ProviderCard
                account={a}
                live={a.active}
                selected={selection?.provider === id && selection.num === a.num}
                onselect={() => show({ provider: id, num: a.num })}
              />
            {/each}
          </div>
        {/if}
      </section>
    {/each}
  </div>

  {#if claudeSelected}
    <Inspector account={claudeSelected} onclose={() => show(null)} onreplacetoken={(a) => (replacing = a)} />
  {:else if otherSelected}
    <ProviderInspector account={otherSelected} onclose={() => show(null)} />
  {/if}
</div>

{#if replacing}
  <AddTokenDialog {replacing} onclose={() => (replacing = null)} />
{/if}
{#if feed.addRequest === "codex-key"}
  <CodexDialog kind="key" onclose={() => (feed.addRequest = null)} />
{:else if feed.addRequest === "gemini-key" || feed.addRequest === "gemini-vertex"}
  <GeminiAddDialog kind={feed.addRequest === "gemini-key" ? "key" : "vertex"} onclose={() => (feed.addRequest = null)} />
{:else if feed.addRequest === "antigravity"}
  <AntigravityAddDialog onclose={() => (feed.addRequest = null)} />
{/if}

<style>
  /* Same length and ease-out as macOS's details animation (smooth, 0.32 s). */
  :global(::view-transition-group(*)) {
    animation-duration: 320ms;
    animation-timing-function: cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  /* The details panel slides with the cards (see show). */
  .layout > :global(aside) {
    view-transition-name: account-details;
  }
  .layout {
    --card-width: 264px;
    display: grid;
    grid-template-columns: 1fr;
    gap: 16px;
  }
  /* The cards column gives way to the details panel down to one card's width, not to its widest
     content's, so the panel stays in the window. */
  .layout.with-inspector {
    grid-template-columns: minmax(var(--card-width), 1fr) minmax(300px, 380px);
  }
  .sections {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .provider {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  /* Fixed-width cards (as macOS CardFlow), the same grid as Claude's. */
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, min(var(--card-width), 100%));
    gap: 16px;
    align-content: start;
  }
  .auto {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--label-2);
  }
  .auto.on {
    color: var(--label);
  }
  .layout :global(.provider-head button) {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
</style>
