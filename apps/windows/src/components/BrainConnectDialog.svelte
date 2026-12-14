<script lang="ts">
  // Connect Notion or Excalidraw+ (`service`), or import an excalidraw.com share link (`service`
  // null). The token goes to the CLI on stdin only.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import type { BrainService } from "../lib/brain";
  import { SERVICE, isShareLink } from "../lib/brainConnections";

  let { service, onclose }: { service: BrainService | null; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let token = $state("");
  let root = $state("");
  let link = $state("");

  const words = $derived(service ? SERVICE[service] : null);
  const ready = $derived(
    service === null ? isShareLink(link) : token.trim() !== "" && (service !== "notion" || root.trim() !== ""),
  );

  onMount(() => {
    brain.error = null;
    dialog.showModal();
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!ready) return;
    const ok =
      service === null
        ? await brain.run("Importing the drawing", { action: "import", link: link.trim() })
        : await brain.run(`Connecting ${SERVICE[service].label}`, {
            action: "connect",
            service,
            token,
            root: service === "notion" ? root.trim() : null,
          });
    if (!ok) return;
    if (service !== null) void brain.sync();
    dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="brain-connect-title" onclose={onclose}>
  <form onsubmit={submit}>
    {#if words && service}
      <h2 id="brain-connect-title">Connect {words.label}</h2>
      <p class="caption secondary">{words.tokenHint}</p>
      <button type="button" class="plain token-link caption" onclick={() => api.openLink(words.tokenUrl).catch((e) => (brain.error = String(e)))}>
        Open {service === "notion" ? "Notion integrations" : "Excalidraw+"}
      </button>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" bind:value={token} aria-label={words.tokenName} placeholder={words.tokenName} autocomplete="off" spellcheck="false" autofocus />
      {#if service === "notion"}
        <input bind:value={root} aria-label="Root page link" placeholder="https://www.notion.so/…" autocomplete="off" spellcheck="false" />
      {/if}
      <p class="caption secondary">{words.mergeHint}</p>
    {:else}
      <h2 id="brain-connect-title">Import Excalidraw link</h2>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={link} aria-label="Share link" placeholder="https://excalidraw.com/#json=…" autocomplete="off" spellcheck="false" autofocus />
      <p class="caption secondary">In Excalidraw: Share › Shareable link. The drawing is saved in drawings/ and opens in Obsidian.</p>
    {/if}
    {#if brain.error}<p class="caption error-text" role="alert">{brain.error}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!ready || !!brain.busy}>{service ? "Connect" : "Import"}</button>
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
