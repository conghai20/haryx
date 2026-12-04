<script lang="ts">
  // Antigravity CLI accounts (the AI section with Antigravity picked), laid out as Claude's: the lead
  // account (the one with the most quota left, the one a run without an account starts as) on a wide
  // card, the others in a grid of cards. Each runs in a folder, signs in (again), renames or goes.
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
  let others = $derived((antigravity.accounts ?? []).filter((a) => a !== lead));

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
    <span>Auto-switch</span>
    <span class="caption tertiary">Run starts as the account with the most quota left</span>
  </label>
  <span class="spacer"></span>
  <button disabled={!!store.busy} onclick={() => (adding = true)}>Add Account</button>
  <button
    class="plain icon-btn"
    aria-label="Refresh Antigravity accounts"
    title="Refresh"
    disabled={antigravity.loading || antigravity.usageLoading}
    onclick={() => antigravity.refresh()}
    ><Icon name="refresh" spinning={antigravity.loading || antigravity.usageLoading} /></button
  >
</div>

{#if antigravity.problem && antigravity.doctor}
  <div class="banner" role="status">
    <span>{antigravity.problem} <code>{antigravity.doctor.install}</code></span>
    <button class="mini" onclick={() => actions.terminal({ kind: "install-antigravity" })}>Install Antigravity CLI</button>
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

{#if antigravity.hint}
  <div class="banner" role="status">
    <span>{antigravity.hint}</span>
    <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={() => (antigravity.hint = null)}>
      <Icon name="close" size={12} />
    </button>
  </div>
{/if}

{#if !antigravity.accounts}
  {#if antigravity.loading}<p class="secondary" role="status">Reading your Antigravity accounts…</p>{/if}
{:else if antigravity.accounts.length === 0}
  <div class="empty">
    <p>No Antigravity accounts yet</p>
    <p class="secondary">
      Personal Google sign-ins (Free, Google One AI Pro and Ultra). Each account gets its own Antigravity profile;
      HaryX never reads your Google sign-in.
    </p>
    <div class="actions">
      <button class="primary" disabled={!!store.busy} onclick={() => (adding = true)}>Add Account</button>
    </div>
  </div>
{:else}
  <div class="cards">
    {#if lead}{@render card(lead, true)}{/if}
    {#each others as a (a.num)}{@render card(a, false)}{/each}
  </div>
  <p class="caption tertiary footer">
    Each account runs in its own Antigravity profile. Quota is read from Google when this pane opens and on Refresh.
  </p>
{/if}

{#snippet card(a: AntigravityAccount, wide: boolean)}
  <ProviderCard
    seed="antigravity|{a.email ?? a.num}"
    mood={mood(a)}
    {wide}
    tag={wide ? (antigravity.autoSwitch ? { text: "Next run", live: true } : { text: "Most quota left", live: false }) : null}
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
        <strong class="truncate" title={antigravityName(a)}>{middleEllipsis(antigravityName(a), wide ? 40 : 24)}</strong>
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
        <QuotaReading usage={antigravity.usage?.get(a.num)} loading={antigravity.usageLoading} size={wide ? 44 : 28} all={wide} />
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
</style>
