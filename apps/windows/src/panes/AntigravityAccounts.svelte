<script lang="ts">
  // Antigravity CLI accounts (the Google tab's sign-ins). agy has no active account, so every sign-in
  // is an equal card in the grid; "Next run" marks the one a run without an account starts as. A
  // card's quota opens on click to every model's window. Each runs in a folder, signs in (again), renames or goes.
  import { onMount } from "svelte";
  import { antigravityName, percentLeft, tightest, type AntigravityAccount } from "../lib/antigravity";
  import { antigravity } from "../lib/antigravity.svelte";
  import { actions } from "../lib/actions";
  import { quotaMood } from "../lib/mascot";
  import { middleEllipsis } from "../lib/tide";
  import { store } from "../lib/store.svelte";
  import type { MenuSection } from "../components/MenuButton.svelte";
  import Icon from "../components/Icon.svelte";
  import AntigravityAddDialog from "../components/AntigravityAddDialog.svelte";
  import ProviderCard from "../components/ProviderCard.svelte";
  import QuotaReading from "../components/QuotaReading.svelte";

  let adding = $state(false);
  let renaming = $state<number | null>(null);
  let draft = $state("");

  onMount(() => void antigravity.refresh());

  function startRename(a: AntigravityAccount) {
    renaming = a.num;
    draft = a.alias ?? "";
  }

  async function saveRename(e: SubmitEvent, a: AntigravityAccount) {
    e.preventDefault();
    if (await antigravity.rename(a, draft)) renaming = null;
  }

  let lead = $derived(antigravity.lead);
  /** Cards opened to their quota by model. */
  let opened = $state(new Set<number>());

  function toggle(a: AntigravityAccount) {
    const next = new Set(opened);
    if (next.has(a.num)) next.delete(a.num);
    else next.add(a.num);
    opened = next;
  }

  function mood(a: AntigravityAccount) {
    const q = tightest(antigravity.usage?.get(a.num)?.quota);
    return quotaMood(a.signedIn, q ? percentLeft(q) : null);
  }

  function menu(a: AntigravityAccount): MenuSection[] {
    return [
      {
        heading: null,
        items: [
          { label: "Run in Terminal…", onpick: () => antigravity.runInFolder(a) },
          { label: a.signedIn ? "Sign In Again" : "Sign In", onpick: () => antigravity.signIn(a) },
          { label: "Rename…", onpick: () => startRename(a), disabled: !!store.busy },
        ],
      },
      { heading: null, items: [{ label: "Remove…", onpick: () => antigravity.remove(a), danger: true, disabled: !!store.busy }] },
    ];
  }
</script>

<div class="toolbar">
  {#if antigravity.loading}<span class="caption secondary" role="status">Reading…</span>{/if}
  <label class="auto" title="Run without an account starts as the one with the most quota left">
    <input
      type="checkbox"
      role="switch"
      class="switch"
      checked={antigravity.autoSwitch}
      onchange={(e) => antigravity.setAutoSwitch(e.currentTarget.checked)}
    />
    <span>Run picks most quota</span>
    <span class="caption secondary">A run without an account starts as the one with the most quota left; agy has no active account to switch</span>
  </label>
  <span class="spacer"></span>
  <button disabled={!!store.busy} onclick={() => (adding = true)}>Add Google Account</button>
  <button
    class="plain icon-btn"
    aria-label="Refresh Google sign-ins"
    title="Refresh"
    disabled={antigravity.loading || antigravity.usageLoading}
    onclick={() => antigravity.refresh()}
    ><Icon name="refresh" spinning={antigravity.loading || antigravity.usageLoading} /></button
  >
</div>

{#if antigravity.problem && antigravity.doctor}
  <div class="banner" role="status">
    <span>{antigravity.problem} <code>{antigravity.doctor.install}</code></span>
    <button class="mini" onclick={() => actions.install("antigravity")}>Install Antigravity CLI</button>
    <button class="mini" onclick={() => antigravity.checkDoctor()}>Check Again</button>
  </div>
{/if}

{#if antigravity.error && !adding}
  <div class="banner error" role="alert" title={antigravity.error.detail}>
    <span>{antigravity.error.text}</span>
    <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={() => (antigravity.error = null)}>
      <Icon name="close" size={12} />
    </button>
  </div>
{/if}

{#if !antigravity.accounts}
  {#if antigravity.loading}<p class="secondary" role="status">Reading your Antigravity accounts…</p>{/if}
{:else if antigravity.accounts.length === 0}
  <div class="empty">
    <p>No Google accounts yet</p>
    <p class="secondary">
      Each one gets its own Antigravity profile; HaryX never reads your Google sign-in.
    </p>
    <div class="actions">
      <button class="primary" disabled={!!store.busy} onclick={() => (adding = true)}>Add Google Account</button>
    </div>
  </div>
{:else}
  <div class="cards">
    {#each antigravity.accounts as a (a.num)}{@render card(a)}{/each}
  </div>
  <p class="caption tertiary footer">
    agy has no active account, so every sign-in is an equal card. Click a card's quota to see it by model. Each account
    runs in its own Antigravity profile; quota is read from Google when this pane opens and on Refresh.
  </p>
{/if}

{#snippet card(a: AntigravityAccount)}
  {@const open = opened.has(a.num)}
  <ProviderCard
    seed="antigravity|{a.email ?? a.num}"
    mood={mood(a)}
    tag={antigravity.autoSwitch && a === lead ? { text: "Next run", live: true } : null}
    menu={menu(a)}
  >
    {#snippet name()}
      {#if renaming === a.num}
        <form class="rename" onsubmit={(e) => saveRename(e, a)}>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            bind:value={draft}
            aria-label="Name for account {a.num}"
            placeholder="No name"
            autofocus
            onkeydown={(e) => e.key === "Escape" && (renaming = null)}
          />
          <button type="submit" class="mini primary" disabled={!!store.busy}>Save</button>
          <button type="button" class="mini" onclick={() => (renaming = null)}>Cancel</button>
        </form>
      {:else}
        <strong class="truncate" title={antigravityName(a)}>{middleEllipsis(antigravityName(a), 24)}</strong>
      {/if}
    {/snippet}
    {#snippet lines()}
      {#if a.signedIn && a.email}
        <span class="caption tertiary truncate" title={a.email}>#{a.num} · {a.email}</span>
      {:else}
        <span class="caption warning">#{a.num} · Not signed in</span>
      {/if}
    {/snippet}
    {#snippet reading()}
      {#if a.signedIn}
        <button
          class="reading-toggle"
          aria-expanded={open}
          title={open ? "Show the least quota left" : "Show its quota by model"}
          onclick={() => toggle(a)}
        >
          <QuotaReading usage={antigravity.usage?.get(a.num)} loading={antigravity.usageLoading} size={28} all={open} compact={!open} />
          <span class="caption secondary more-line">{open ? "Hide models" : "All models"} <span class="chevron" class:open aria-hidden="true">›</span></span>
        </button>
      {/if}
    {/snippet}
    {#snippet actions()}
      {#if a.signedIn}
        <button class="mini" onclick={() => antigravity.runInFolder(a)}>Run in Terminal…</button>
      {:else}
        <button class="mini sign-in" onclick={() => antigravity.signIn(a)}>Sign In</button>
      {/if}
    {/snippet}
  </ProviderCard>
{/snippet}

{#if adding}
  <AntigravityAddDialog onclose={() => (adding = false)} />
{/if}

<style>
  .toolbar button,
  .auto > span:not(.caption) {
    white-space: nowrap;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }
  .spacer {
    flex: 1;
  }
  .icon-btn {
    display: inline-flex;
  }
  .banner {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-bottom: 8px;
  }
  .banner > span {
    flex: 1;
  }
  .dismiss {
    padding: 2px 4px;
  }
  code {
    user-select: all;
    white-space: nowrap;
  }
  .empty {
    padding: 24px;
    border-radius: var(--radius-card);
    background: var(--fill);
  }
  .empty p {
    margin: 0 0 4px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 10px;
  }
  .auto {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .auto .caption {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Fixed-width cards, as Claude's grid (macOS CardFlow). */
  .cards {
    --card-width: 264px;
    display: grid;
    grid-template-columns: repeat(auto-fill, min(var(--card-width), 100%));
    gap: 16px;
    align-content: start;
  }
  .warning {
    color: var(--amber);
  }
  .rename {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .rename input {
    min-width: 0;
    flex: 1;
  }
  /* Dark text on the dark theme's bright amber, as Claude's Sign in again. */
  .sign-in {
    background: var(--amber);
    color: light-dark(white, #1c1c1c);
  }
  .footer {
    margin: 12px 0 0;
  }
  .reading-toggle {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
    margin: -6px;
    padding: 6px;
    width: calc(100% + 12px);
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
    border-radius: var(--radius-control);
    transition: background-color 120ms ease-out;
  }
  .reading-toggle:hover {
    background: color-mix(in srgb, var(--fill-strong) 50%, transparent);
  }
  .more-line {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .chevron {
    display: inline-block;
    transition: transform 150ms ease-out;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .reading-toggle,
    .chevron {
      transition: none;
    }
  }
</style>
