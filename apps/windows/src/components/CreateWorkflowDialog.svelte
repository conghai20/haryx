<script lang="ts">
  // Create with AI: describe a workflow, an AI agent drafts it read-only in the vault, and the
  // user reads the draft before anything is applied. Cancel while drafting kills the CLI process.
  import { onDestroy, onMount } from "svelte";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import {
    MAX_DESCRIPTION,
    parseGenerated,
    parseWorkflowDiff,
    providerNotice,
    validDescription,
    validName,
    elapsedText,
    workflowNote,
    type GeneratedWorkflow,
    type WorkflowProvider,
  } from "../lib/brainWorkflows";

  let { providers, existing, onclose, ondone }: { providers: WorkflowProvider[]; existing: string[]; onclose: () => void; ondone: () => unknown } = $props();

  let dialog: HTMLDialogElement;
  // svelte-ignore state_referenced_locally
  let providerId = $state(providers[0]?.id ?? "");
  let name = $state("");
  let description = $state("");
  let replace = $state(false);
  let phase = $state<"form" | "generating" | "draft">("form");
  let error = $state<string | null>(null);
  let draft = $state<GeneratedWorkflow | null>(null);
  let draftText = $state("");
  let cancelled = false;
  let elapsed = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;

  function stopTimer() {
    clearInterval(timer);
    timer = undefined;
  }
  onDestroy(stopTimer);

  const provider = $derived(providers.find((p) => p.id === providerId));
  const taken = $derived(existing.includes(name));
  const nameOk = $derived(validName(name));
  const canGenerate = $derived(!!provider && nameOk && validDescription(description) && (!taken || replace));

  onMount(() => dialog.showModal());

  async function generate(e: SubmitEvent) {
    e.preventDefault();
    if (!canGenerate) return;
    phase = "generating";
    error = null;
    cancelled = false;
    elapsed = 0;
    stopTimer();
    timer = setInterval(() => (elapsed += 1), 1000);
    try {
      const doc = await api.brain({ action: "workflowGenerate", provider: providerId, name, description: description.trim(), replace: taken && replace });
      const made = parseGenerated(doc);
      if (!made) throw new Error("The agent's answer was not a workflow.");
      draftText = parseWorkflowDiff(await api.brain({ action: "workflowDiff", name: made.name }));
      draft = made;
      phase = "draft";
    } catch (e) {
      if (!cancelled) error = e instanceof Error ? e.message : String(e);
      phase = "form";
    } finally {
      stopTimer();
      await ondone();
    }
  }

  function cancel() {
    if (phase === "generating") {
      cancelled = true;
      void api.brainGenerateCancel();
    } else dialog.close();
  }

  async function apply() {
    if (!draft?.workflow.sha256) return;
    brain.error = null;
    if (await brain.run("Applying the workflow", { action: "workflowApply", name: draft.name, sha: draft.workflow.sha256 })) {
      await ondone();
      dialog.close();
    } else error = brain.error;
  }

  async function discard() {
    if (!draft) return;
    brain.error = null;
    if (await brain.run("Deleting the draft", { action: "workflowRemove", name: draft.name, delete: true })) {
      await ondone();
      dialog.close();
    } else error = brain.error;
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="workflow-create-title"
  onclose={onclose}
  oncancel={(e) => {
    // Escape while drafting stops the draft; the dialog stays.
    if (phase === "generating") {
      e.preventDefault();
      cancel();
    }
  }}
>
  <form onsubmit={generate}>
    <h2 id="workflow-create-title">{phase === "draft" ? "Your AI agents on this PC will follow these steps once you apply" : "Create with AI"}</h2>
    {#if phase === "draft" && draft}
      <p class="caption secondary">{draft.name}</p>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <pre role="region" tabindex="0" aria-label="Workflow draft">{draftText}</pre>
      {#if error}<p class="caption error-text" role="alert">{error}</p>{/if}
      <div class="buttons">
        <button type="button" class="destructive" disabled={!!brain.busy} onclick={discard}>Discard</button>
        <button type="button" disabled={!!brain.busy} onclick={() => brain.openNote(workflowNote(draft!.name))}>Edit in Obsidian</button>
        <button type="button" class="primary" disabled={!!brain.busy || !draft.workflow.sha256} onclick={apply}>Apply</button>
      </div>
    {:else}
      <label class="field">
        <span class="caption secondary">Agent</span>
        <select bind:value={providerId} disabled={phase === "generating"}>
          {#each providers as p (p.id)}<option value={p.id}>{p.title}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span class="caption secondary">Name</span>
        <input bind:value={name} disabled={phase === "generating"} placeholder="podcast-actions" autocomplete="off" spellcheck="false" />
      </label>
      {#if name && !nameOk}
        <p class="caption error-text">Use lowercase letters, digits and dashes (up to 64), not starting with a dash.</p>
      {:else if taken}
        <p class="caption error-text">A workflow with this name exists</p>
        <label class="check caption"><input type="checkbox" bind:checked={replace} disabled={phase === "generating"} /> Replace it</label>
      {/if}
      <label class="field">
        <span class="caption secondary">Description</span>
        <textarea
          bind:value={description}
          disabled={phase === "generating"}
          rows="5"
          maxlength={MAX_DESCRIPTION}
          placeholder="For each podcast I paste, list three actions and link the concepts they touch"
        ></textarea>
      </label>
      {#if provider}<p class="caption secondary">{providerNotice(provider.title)}</p>{/if}
      {#if phase === "generating"}
        <p class="caption secondary" role="status"><progress aria-label="Drafting"></progress> {provider?.title ?? "The agent"} is drafting… {elapsedText(elapsed)} — this can take a few minutes</p>
      {/if}
      {#if error}<p class="caption error-text" role="alert">{error}</p>{/if}
      <div class="buttons">
        <button type="button" onclick={cancel}>Cancel</button>
        <button type="submit" class="primary" disabled={!canGenerate || phase === "generating"}>Generate</button>
      </div>
    {/if}
  </form>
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
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  textarea {
    resize: vertical;
    font: inherit;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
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
  .error-text {
    color: var(--red-text);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
