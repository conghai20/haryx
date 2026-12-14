<script lang="ts">
  // Paste a GitHub token for Second brain. It goes to `haryx brain auth --token -` on stdin only.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { NEW_TOKEN_URL } from "../lib/brain";

  let { onclose }: { onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let token = $state("");

  onMount(() => dialog.showModal());

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!token.trim()) return;
    if (await brain.signIn("Saving the token", { action: "authToken", token })) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="brain-token-title" onclose={onclose}>
  <form onsubmit={submit}>
    <h2 id="brain-token-title">Paste a GitHub token</h2>
    <p class="caption secondary">Use a fine-grained token with Contents read and write on this repository only.</p>
    <button type="button" class="plain token-link caption" onclick={() => api.openLink(NEW_TOKEN_URL).catch((e) => (brain.error = String(e)))}>
      Create a token on GitHub
    </button>
    <!-- svelte-ignore a11y_autofocus -->
    <input type="password" bind:value={token} aria-label="GitHub token" autocomplete="off" spellcheck="false" autofocus />
    {#if brain.error}<p class="caption error-text" role="alert">{brain.error}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!token.trim() || !!brain.busy}>Use token</button>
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
  .error-text {
    color: var(--red-text);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
