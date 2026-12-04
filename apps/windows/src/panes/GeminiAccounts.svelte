<script lang="ts">
  // Gemini CLI accounts (the AI section with Gemini picked), laid out as Claude's: the default (the
  // account a plain `gemini` uses) on a wide card, the others in a grid of cards. Make one the
  // default, run Gemini as one in a folder, rename or remove it, and add new ones.
  import { onMount } from "svelte";
  import { doctorProblem, geminiKind, geminiName, type GeminiAccount } from "../lib/gemini";
  import { gemini } from "../lib/gemini.svelte";
  import { actions } from "../lib/actions";
  import { store } from "../lib/store.svelte";
  import { middleEllipsis } from "../lib/tide";
  import type { MenuSection } from "../components/MenuButton.svelte";
  import Icon from "../components/Icon.svelte";
  import GeminiAddDialog from "../components/GeminiAddDialog.svelte";
  import ProviderCard from "../components/ProviderCard.svelte";

  let adding = $state<"key" | "vertex" | null>(null);
  let renaming = $state<number | null>(null);
  let draft = $state("");

  let problem = $derived(gemini.doctor ? doctorProblem(gemini.doctor) : null);

  onMount(() => {
    void gemini.load();
    void gemini.checkDoctor();
  });

  function startRename(a: GeminiAccount) {
    renaming = a.num;
    draft = a.alias ?? "";
  }

  async function saveRename(e: SubmitEvent, a: GeminiAccount) {
    e.preventDefault();
    if (await gemini.rename(a, draft)) renaming = null;
  }

  let lead = $derived(gemini.accounts.find((a) => a.active) ?? null);
  let others = $derived(gemini.accounts.filter((a) => a !== lead));

  function menu(a: GeminiAccount): MenuSection[] {
    return [
      {
        heading: null,
        items: [
          ...(a.active ? [] : [{ label: "Make Default", onpick: () => gemini.makeDefault(a), disabled: !!store.busy }]),
          { label: "Run in Terminal…", onpick: () => gemini.runInFolder(a) },
          { label: "Rename…", onpick: () => startRename(a), disabled: !!store.busy },
        ],
      },
      { heading: null, items: [{ label: "Remove…", onpick: () => gemini.remove(a), danger: true, disabled: !!store.busy }] },
    ];
  }

</script>

<div class="toolbar">
  {#if gemini.loading}<span class="caption secondary" role="status">Reading…</span>{/if}
  <span class="spacer"></span>
  <button disabled={!!store.busy} onclick={() => (adding = "key")}>Add API Key</button>
  <button disabled={!!store.busy} onclick={() => (adding = "vertex")}>Add Vertex Project</button>
  <button
    class="plain icon-btn"
    aria-label="Refresh Gemini accounts"
    title="Refresh"
    disabled={gemini.loading}
    onclick={() => {
      void gemini.load();
      void gemini.checkDoctor();
    }}><Icon name="refresh" spinning={gemini.loading} /></button
  >
</div>

{#if problem && gemini.doctor}
  <div class="banner" role="status">
    <span>{problem} <code>{gemini.doctor.install}</code></span>
    <button class="mini" onclick={() => actions.terminal({ kind: "install-gemini" })}>Install Gemini CLI</button>
    <button class="mini" onclick={() => gemini.checkDoctor()}>Check Again</button>
  </div>
{/if}

{#if gemini.error && adding === null}
  <div class="banner error" role="alert" title={gemini.error.detail}>
    <span>{gemini.error.text}</span>
    <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={() => (gemini.error = null)}>
      <Icon name="close" size={12} />
    </button>
  </div>
{/if}

{#if gemini.warnings.length > 0}
  <div class="banner" role="status">
    <span>{gemini.warnings.join(" ")}</span>
    <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={() => (gemini.warnings = [])}>
      <Icon name="close" size={12} />
    </button>
  </div>
{/if}

{#if !gemini.list}
  {#if gemini.loading}<p class="secondary" role="status">Reading your Gemini accounts…</p>{/if}
{:else if gemini.accounts.length === 0}
  <div class="empty">
    <p>No Gemini accounts yet</p>
    <p class="secondary">
      HaryX keeps Gemini API keys and Vertex AI projects. Personal Google sign-ins moved to Antigravity CLI.
    </p>
    <div class="actions">
      <button class="primary" onclick={() => (adding = "key")}>Add API Key</button>
      <button onclick={() => (adding = "vertex")}>Add Vertex Project</button>
    </div>
  </div>
{:else}
  <div class="cards">
    {#if lead}{@render card(lead, true)}{/if}
    {#each others as a (a.num)}{@render card(a, false)}{/each}
  </div>
  <p class="caption tertiary footer">
    The default is the account a plain <code>gemini</code> uses. Run in Terminal… opens an account in a folder without
    changing the default.
  </p>
{/if}

{#snippet card(a: GeminiAccount, wide: boolean)}
  <ProviderCard seed="gemini|{a.num}" mood="idle" {wide} tag={a.active ? { text: "Default", live: true } : null} menu={menu(a)}>
    {#snippet name()}
      {#if renaming === a.num}
        <form class="rename" onsubmit={(e) => saveRename(e, a)}>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            bind:value={draft}
            aria-label="Alias for account {a.num}"
            placeholder="No alias"
            autofocus
            onkeydown={(e) => e.key === "Escape" && (renaming = null)}
          />
          <button type="submit" class="mini primary" disabled={!!store.busy}>Save</button>
          <button type="button" class="mini" onclick={() => (renaming = null)}>Cancel</button>
        </form>
      {:else}
        <strong class="truncate" title={geminiName(a)}>{middleEllipsis(geminiName(a), wide ? 40 : 24)}</strong>
      {/if}
    {/snippet}
    {#snippet lines()}
      <span class="caption tertiary truncate" title={geminiKind(a)}>#{a.num} · {geminiKind(a)}</span>
      {#if wide}<span class="caption secondary note">A plain <code>gemini</code> command uses this account.</span>{/if}
    {/snippet}
    {#snippet actions()}
      {#if !a.active}
        <button class="mini" disabled={!!store.busy} onclick={() => gemini.makeDefault(a)}>Make Default</button>
      {/if}
      <button class="mini" onclick={() => gemini.runInFolder(a)}>Run in Terminal…</button>
    {/snippet}
  </ProviderCard>
{/snippet}

{#if adding}
  <GeminiAddDialog kind={adding} onclose={() => (adding = null)} />
{/if}

<style>
  .toolbar button {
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
  /* Fixed-width cards, as Claude's grid (macOS CardFlow). */
  .cards {
    --card-width: 264px;
    display: grid;
    grid-template-columns: repeat(auto-fill, min(var(--card-width), 100%));
    gap: 16px;
    align-content: start;
  }
  .note {
    margin-top: 4px;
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
  .footer {
    margin: 12px 0 0;
  }
</style>
