<script lang="ts">
  // Gemini CLI accounts (the AI section with Gemini picked): API keys and Vertex AI projects from
  // `haryx ai --provider gemini list`. Make one the default a plain `gemini` uses, run Gemini as one
  // in a folder, rename or remove it, and add new ones.
  import { onMount } from "svelte";
  import { doctorProblem, geminiKind, geminiName, type GeminiAccount } from "../lib/gemini";
  import { gemini } from "../lib/gemini.svelte";
  import { store } from "../lib/store.svelte";
  import Icon from "../components/Icon.svelte";
  import GeminiAddDialog from "../components/GeminiAddDialog.svelte";

  let adding = $state<"key" | "vertex" | null>(null);
  let renaming = $state<number | null>(null);
  let draft = $state("");
  let copied = $state(false);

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

  async function copyInstall() {
    if (!gemini.doctor) return;
    try {
      await navigator.clipboard.writeText(gemini.doctor.install);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (e) {
      store.fail(e, "Couldn't copy the command");
    }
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
    <button class="mini" onclick={copyInstall}>{copied ? "Copied" : "Copy Command"}</button>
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
  <ul>
    {#each gemini.accounts as a (a.num)}
      <li class:active={a.active}>
        <span class="num caption tertiary">{a.num}</span>
        <div class="grow">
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
            <div class="title">
              <span class="truncate">{geminiName(a)}</span>
              {#if a.active}<span class="badge live">Default</span>{/if}
            </div>
          {/if}
          <div class="caption secondary truncate" title={geminiKind(a)}>{geminiKind(a)}</div>
        </div>
        <div class="row-actions">
          {#if !a.active}
            <button class="mini" disabled={!!store.busy} onclick={() => gemini.makeDefault(a)}>Make Default</button>
          {/if}
          <button class="mini" onclick={() => gemini.runInFolder(a)}>Run in Terminal…</button>
          <button class="mini" disabled={!!store.busy || renaming === a.num} onclick={() => startRename(a)}>Rename</button>
          <button class="mini danger" disabled={!!store.busy} onclick={() => gemini.remove(a)}>Remove</button>
        </div>
      </li>
    {/each}
  </ul>
  <p class="caption tertiary footer">
    The default is the account a plain <code>gemini</code> uses. Run in Terminal… opens an account in a folder without
    changing the default.
  </p>
{/if}

{#if adding}
  <GeminiAddDialog kind={adding} onclose={() => (adding = null)} />
{/if}

<style>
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
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 8px;
    border-top: 1px solid var(--separator);
  }
  li:first-child {
    border-top: none;
  }
  .num {
    width: 20px;
    text-align: right;
    flex: none;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }
  .rename {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .row-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }
  .footer {
    margin: 12px 0 0;
  }
  .danger:not(:disabled) {
    color: var(--red);
  }
</style>
