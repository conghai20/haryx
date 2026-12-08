<script lang="ts">
  // Add Account for Antigravity CLI: an optional name, then `add` and the sign-in window.
  import { onMount } from "svelte";
  import { antigravity } from "../lib/antigravity.svelte";
  import { store } from "../lib/store.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let alias = $state("");

  onMount(() => {
    antigravity.error = null;
    dialog.showModal();
  });

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (store.busy) return;
    if (await antigravity.add(alias)) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="antigravity-add-title" onclose={onclose}>
  <form onsubmit={add}>
    <h2 id="antigravity-add-title">Add Account</h2>
    <p class="caption secondary">
      HaryX makes the account's own Antigravity profile, then opens a window for you to sign in with Google.
    </p>
    <label class="field">
      <span>Name</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={alias} placeholder="Optional, e.g. personal" autocomplete="off" autofocus />
    </label>
    {#if antigravity.error}<p class="caption problem" role="alert">{antigravity.error.text}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!!store.busy}>Add</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(420px, calc(100vw - 32px));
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
    grid-template-columns: 60px 1fr;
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
