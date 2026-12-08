<script lang="ts">
  // Codex's two dialogs: Add API Key (an OpenAI key, sent on stdin as `add-key -`, never in process
  // arguments) and Continue Session (a Codex session id handed to another account: `handoff`).
  import { onMount } from "svelte";
  import { codex } from "../lib/codex.svelte";
  import { codexName, isSessionId, type CodexAccount } from "../lib/codex";
  import { store } from "../lib/store.svelte";

  let {
    kind,
    account = null,
    onclose,
  }: { kind: "key" | "handoff"; account?: CodexAccount | null; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let alias = $state("");
  let key = $state("");
  let session = $state("");

  let canSubmit = $derived(!store.busy && (kind === "key" ? key.trim() !== "" : isSessionId(session)));

  onMount(() => {
    codex.error = null;
    dialog.showModal();
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!canSubmit) return;
    if (kind === "handoff") {
      if (account) await codex.handoff(session, account);
      dialog.close();
      return;
    }
    const ok = await codex.addKey(alias, key);
    // The key leaves the form either way; a failure is shown here and on the pane.
    key = "";
    if (ok) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="codex-dialog-title" onclose={onclose}>
  <form onsubmit={submit}>
    {#if kind === "key"}
      <h2 id="codex-dialog-title">Add OpenAI API Key</h2>
      <p class="caption secondary">
        Codex bills API keys per token. The key is stored encrypted and passed over stdin, never in process arguments.
      </p>
      <label class="field">
        <span>Alias</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input bind:value={alias} placeholder="Optional, e.g. api" autocomplete="off" autofocus />
      </label>
      <label class="field">
        <span>API key</span>
        <input type="password" bind:value={key} autocomplete="off" spellcheck="false" required />
      </label>
    {:else}
      <h2 id="codex-dialog-title">Continue a Session on {account ? codexName(account) : "Another Account"}</h2>
      <p class="caption secondary">
        Switches Codex to this account, then opens <code>codex resume</code> with the session in a terminal. Copy the id
        from the session's first line or from <code>codex resume</code>'s list.
      </p>
      <label class="field">
        <span>Session id</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input bind:value={session} placeholder="0199a1b2-…" autocomplete="off" spellcheck="false" autofocus required />
      </label>
    {/if}
    {#if codex.error}<p class="caption problem" role="alert">{codex.error.text}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!canSubmit}>{kind === "key" ? "Add" : "Continue"}</button>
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
