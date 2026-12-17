<script lang="ts">
  // Shows what Apply would link: the whole text of a new workflow, or what changed in one already
  // applied. Apply passes the checksum of the text the user was shown; the CLI refuses if the
  // vault file changed since.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { diffLineKind, parseWorkflowDiff, reviewTitle, type Workflow } from "../lib/brainWorkflows";

  let { workflow, onclose, ondone }: { workflow: Workflow; onclose: () => void; ondone: () => unknown } = $props();

  let dialog: HTMLDialogElement;
  let diff = $state<string | null>(null);
  let loadError = $state<string | null>(null);

  onMount(() => {
    brain.error = null;
    dialog.showModal();
    api
      .brain({ action: "workflowDiff", name: workflow.name })
      .then((doc) => (diff = parseWorkflowDiff(doc)))
      .catch((e) => (loadError = e instanceof Error ? e.message : String(e)));
  });

  async function apply() {
    if (!workflow.sha256) return;
    const ok = await brain.run("Applying the workflow", { action: "workflowApply", name: workflow.name, sha: workflow.sha256 });
    await ondone();
    if (ok) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="workflow-review-title" onclose={onclose}>
  <h2 id="workflow-review-title">{reviewTitle(workflow.state)}</h2>
  <p class="caption secondary">{workflow.name}</p>
  {#if loadError}
    <p class="caption error-text" role="alert">{loadError}</p>
  {:else if diff === null}
    <p class="caption secondary" role="status">Loading…</p>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    {#if diff}
      <pre role="region" tabindex="0" aria-label="Workflow text">{#each diff.split("\n") as line}<span class={diffLineKind(line)}>{line}
</span>{/each}</pre>
    {:else}
      <p class="caption secondary">No changes since it was applied here.</p>
    {/if}
  {/if}
  {#if brain.error}<p class="caption error-text" role="alert">{brain.error}</p>{/if}
  <div class="buttons">
    <button type="button" onclick={() => dialog.close()}>Cancel</button>
    <button type="button" class="primary" disabled={!diff || !workflow.sha256 || !!brain.busy} onclick={apply}>Apply</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(640px, calc(100vw - 32px));
    padding: 20px;
    border: 1px solid var(--separator);
    border-radius: var(--radius-card);
    background: var(--surface);
    color: inherit;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.3);
  }
  dialog[open] {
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
  pre {
    margin: 0;
    max-height: 50vh;
    overflow: auto;
    padding: 10px;
    background: var(--fill);
    font-family: var(--font-mono);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .add {
    font-weight: 600;
  }
  .del {
    color: var(--label-2);
    text-decoration: line-through;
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
