<script lang="ts">
  // Antigravity CLI accounts (the AI section with Antigravity picked): personal Google sign-ins from
  // `haryx ai --provider antigravity list`, each with its quota from `usage`. Run Antigravity as one
  // in a folder, sign it in (again), rename or remove it, and add new ones.
  import { onMount } from "svelte";
  import { antigravityName, percentLeft, quotaLabel, windowLabel, type AntigravityAccount } from "../lib/antigravity";
  import { antigravity } from "../lib/antigravity.svelte";
  import { actions } from "../lib/actions";
  import { store } from "../lib/store.svelte";
  import Icon from "../components/Icon.svelte";
  import AntigravityAddDialog from "../components/AntigravityAddDialog.svelte";

  /** Below this share left, a quota bar turns amber. */
  const LOW_QUOTA = 20;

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
</script>

<div class="toolbar">
  {#if antigravity.loading}<span class="caption secondary" role="status">Reading…</span>{/if}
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
  <ul>
    {#each antigravity.accounts as a (a.num)}
      {@const usage = antigravity.usage?.get(a.num)}
      <li>
        <span class="num caption tertiary">{a.num}</span>
        <div class="grow">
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
            <div class="title truncate">{antigravityName(a)}</div>
          {/if}
          {#if a.signedIn && a.email}
            <div class="caption secondary truncate" title={a.email}>{a.email}</div>
          {:else}
            <div class="caption warning">Not signed in</div>
          {/if}
          {#if usage?.quota}
            <div class="quota">
              {#each usage.quota as q, i (i)}
                <div class="meter" title={q.resetTime ?? undefined}>
                  <span class="caption secondary truncate">{q.group} · {windowLabel(q.window)}</span>
                  <span class="track" aria-hidden="true">
                    <span class="fill" class:low={percentLeft(q) < LOW_QUOTA} style:width="{percentLeft(q)}%"></span>
                  </span>
                  <span class="caption secondary">{quotaLabel(q)}</span>
                </div>
              {/each}
            </div>
          {:else if usage?.error}
            <div class="caption tertiary">Quota: {usage.error}</div>
          {:else if antigravity.usageLoading}
            <div class="caption tertiary" role="status">Reading quota…</div>
          {/if}
        </div>
        <div class="row-actions">
          <button class="mini" onclick={() => antigravity.runInFolder(a)}>Run in Terminal…</button>
          <button class="mini" class:primary={!a.signedIn} onclick={() => antigravity.signIn(a)}
            >{a.signedIn ? "Sign In Again" : "Sign In"}</button
          >
          <button class="mini" disabled={!!store.busy || renaming === a.num} onclick={() => startRename(a)}>Rename</button>
          <button class="mini danger" disabled={!!store.busy} onclick={() => antigravity.remove(a)}>Remove</button>
        </div>
      </li>
    {/each}
  </ul>
  <p class="caption tertiary footer">
    Each account runs in its own Antigravity profile. Quota is read from Google when this pane opens and on Refresh.
  </p>
{/if}

{#if adding}
  <AntigravityAddDialog onclose={() => (adding = false)} />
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
    align-items: flex-start;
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
    font-weight: 600;
  }
  .warning {
    color: var(--amber);
  }
  .rename {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .quota {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 6px;
  }
  .meter {
    display: grid;
    grid-template-columns: minmax(0, 160px) minmax(60px, 1fr) auto;
    align-items: center;
    gap: 8px;
  }
  .track {
    height: 4px;
    border-radius: 2px;
    background: var(--track);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--label-2);
  }
  .fill.low {
    background: var(--amber);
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
