<script lang="ts">
  // Add API Key and Add Vertex Project for Gemini CLI. Keys travel on stdin (`add-key -`,
  // `add-vertex --key -`), never in process arguments.
  import { onMount } from "svelte";
  import { gemini } from "../lib/gemini.svelte";
  import { store } from "../lib/store.svelte";

  let { kind, onclose }: { kind: "key" | "vertex"; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let alias = $state("");
  let key = $state("");
  let project = $state("");
  let location = $state("us-central1");

  let canAdd = $derived(
    !store.busy && (kind === "key" ? key.trim() !== "" : project.trim() !== "" && location.trim() !== ""),
  );

  onMount(() => {
    gemini.error = null;
    dialog.showModal();
  });

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!canAdd) return;
    const ok = kind === "key" ? await gemini.addKey(alias, key) : await gemini.addVertex(project, location, key, alias);
    // The key leaves the form either way; a failure is shown on the pane.
    key = "";
    if (ok) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="gemini-add-title" onclose={onclose}>
  <form onsubmit={add}>
    {#if kind === "key"}
      <h2 id="gemini-add-title">Add API Key</h2>
      <p class="caption secondary">
        A Gemini API key from Google AI Studio. It is stored encrypted and passed over stdin, never in process
        arguments.
      </p>
    {:else}
      <h2 id="gemini-add-title">Add Vertex Project</h2>
      <p class="caption secondary">
        A Google Cloud project with Vertex AI. Leave the key empty to use Application Default Credentials, or paste an
        express-mode key.
      </p>
    {/if}
    <label class="field">
      <span>Alias</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={alias} placeholder="Optional, e.g. work" autocomplete="off" autofocus={kind === "key"} />
    </label>
    {#if kind === "vertex"}
      <label class="field">
        <span>Project</span>
        <input bind:value={project} placeholder="my-project" autocomplete="off" spellcheck="false" required />
      </label>
      <label class="field">
        <span>Location</span>
        <input bind:value={location} autocomplete="off" spellcheck="false" required />
      </label>
    {/if}
    <label class="field">
      <span>{kind === "key" ? "API key" : "Express key"}</span>
      <input
        type="password"
        bind:value={key}
        placeholder={kind === "key" ? "" : "Optional"}
        autocomplete="off"
        spellcheck="false"
        required={kind === "key"}
      />
    </label>
    {#if gemini.error}<p class="caption problem" role="alert">{gemini.error.text}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!canAdd}>Add</button>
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
