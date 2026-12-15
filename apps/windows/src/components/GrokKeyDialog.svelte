<script lang="ts">
  // Grok's Add API Key: an xAI key, sent on stdin as `add-key -`, never in process arguments.
  import { onMount } from "svelte";
  import { store } from "../lib/store.svelte";
  import { swap } from "../lib/swap.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let alias = $state("");
  let key = $state("");
  let canSubmit = $derived(!store.busy && key.trim() !== "");
  let error = $derived(swap.error.grok ?? null);

  onMount(() => {
    swap.dismissError("grok");
    dialog.showModal();
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!canSubmit) return;
    const ok = await swap.addKey(alias, key);
    key = "";
    if (ok) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="grok-key-title" aria-describedby="grok-key-about" onclose={onclose}>
  <form onsubmit={submit}>
    <h2 id="grok-key-title">Add xAI API Key</h2>
    <p class="caption secondary" id="grok-key-about">Grok bills API keys per token. The key is stored encrypted and passed over stdin, never in process arguments.</p>
    <label class="field">
      <span>API key</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" bind:value={key} autocomplete="off" spellcheck="false" required autofocus />
    </label>
    <label class="field">
      <span>Name (optional)</span>
      <input bind:value={alias} autocomplete="off" />
    </label>
    {#if error}<p class="caption problem" role="alert">{error.text}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!canSubmit}>Add</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(480px, calc(100vw - 32px));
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
  .field {
    display: grid;
    grid-template-columns: 90px 1fr;
    align-items: center;
    gap: 8px;
  }
  .problem {
    color: var(--red-text);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
