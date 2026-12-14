<script lang="ts">
  // Connect Notion: its integration token and root page link. The token goes to the CLI on stdin
  // only.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import type { BrainService } from "../lib/brain";
  import { SERVICE } from "../lib/brainConnections";

  let { service, onclose }: { service: BrainService; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let token = $state("");
  let root = $state("");

  const words = $derived(SERVICE[service]);
  const ready = $derived(token.trim() !== "" && root.trim() !== "");

  onMount(() => {
    brain.error = null;
    dialog.showModal();
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!ready) return;
    const ok = await brain.run(`Connecting ${words.label}`, { action: "connect", service, token, root: root.trim() });
    if (!ok) return;
    void brain.sync();
    dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="brain-connect-title" onclose={onclose}>
  <form onsubmit={submit}>
    <h2 id="brain-connect-title">Connect {words.label}</h2>
    <p class="caption secondary">{words.tokenHint}</p>
    <button type="button" class="plain token-link caption" onclick={() => api.openLink(words.tokenUrl).catch((e) => (brain.error = String(e)))}>
      Open Notion integrations
    </button>
    <!-- svelte-ignore a11y_autofocus -->
    <input type="password" bind:value={token} aria-label={words.tokenName} placeholder={words.tokenName} autocomplete="off" spellcheck="false" autofocus />
    <input bind:value={root} aria-label="Root page link" placeholder="https://www.notion.so/…" autocomplete="off" spellcheck="false" />
    <p class="caption secondary">{words.mergeHint}</p>
    {#if brain.error}<p class="caption error-text" role="alert">{brain.error}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!ready || !!brain.busy}>Connect</button>
    </div>
  </form>
</dialog>

<style>
  .token-link {
    align-self: flex-start;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  dialog {
    width: min(460px, calc(100vw - 32px));
    padding: 20px;
    border: 1px solid var(--separator);
    border-radius: var(--radius-card);
    background: var(--surface);
    color: inherit;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.3);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  p {
    margin: 0;
  }
  .error-text {
    color: var(--red-text);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
