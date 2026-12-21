<script lang="ts">
  // The Second brain page's Workflows group: the workflows in the vault's `_workflows/`, each
  // linked into this PC's AI agents only after Apply here. Same layout and words as macOS.
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import {
    BUSY_TITLE,
    DELETE_MESSAGE,
    EMPTY_TEXT,
    SECTION_NOTE,
    agentsTitle,
    NO_PROVIDER_TEXT,
    STATE_LABEL,
    linkedText,
    parseWorkflowList,
    workflowNote,
    type Workflow,
    type WorkflowList,
  } from "../lib/brainWorkflows";
  import Setting from "./Setting.svelte";
  import MenuButton, { type MenuSection } from "./MenuButton.svelte";
  import CreateWorkflowDialog from "./CreateWorkflowDialog.svelte";
  import WorkflowReviewDialog from "./WorkflowReviewDialog.svelte";
  import WorkflowRunRows from "./WorkflowRunRows.svelte";
  import { RUN_NOTE } from "../lib/brainWorkflowRuns";

  let list = $state<WorkflowList | null>(null);
  let reviewing = $state<Workflow | null>(null);
  let creating = $state(false);
  // The workflow being run now (long; one at a time), so the other Run now buttons wait.
  let running = $state<string | null>(null);
  // The last failed action, shown under the rows; cleared by the next action.
  let actionError = $state<string | null>(null);
  const busyTitle = $derived(brain.busy ? BUSY_TITLE : undefined);

  async function load() {
    try {
      list = parseWorkflowList(await api.brain({ action: "workflowList" }));
    } catch (e) {
      brain.error = e instanceof Error ? e.message : String(e);
    }
  }

  // On first show, and again each time a sync finishes.
  $effect(() => {
    void brain.status?.lastSyncAt;
    void load();
  });

  async function act(label: string, action: Parameters<typeof brain.run>[1]) {
    actionError = null;
    if (!(await brain.run(label, action))) actionError = brain.error;
    await load();
  }

  async function remove(w: Workflow) {
    const sure = await ask(DELETE_MESSAGE, { title: `Delete ${w.name}?`, kind: "warning", okLabel: "Delete", cancelLabel: "Cancel" });
    if (sure) void act("Deleting the workflow", { action: "workflowRemove", name: w.name, delete: true });
  }

  function menu(w: Workflow): MenuSection[] {
    const here = w.state === "applied" || w.state === "changed";
    return [
      {
        heading: null,
        items: [
          { label: "Open in Obsidian", onpick: () => brain.openNote(workflowNote(w.name)) },
          ...(here ? [{ label: "Remove from this PC's agents", onpick: () => act("Removing the workflow", { action: "workflowRemove", name: w.name, delete: false }) }] : []),
          { label: "Delete…", danger: true, onpick: () => remove(w) },
        ],
      },
    ];
  }

  const ready = $derived((list?.providers ?? []).filter((p) => p.ready));
  const presets = $derived((list?.presets ?? []).filter((p) => !p.added));
  const firstPreset = $derived(presets[0]);
  // The empty row already offers the first preset; the menu is for the rest.
  const menuPresets = $derived((list?.workflows.length ?? 0) === 0 ? presets.slice(1) : presets);
  const presetMenu = $derived<MenuSection[]>([
    { heading: null, items: menuPresets.map((p) => ({ label: p.title, detail: p.description, onpick: () => act("Adding the preset", { action: "workflowAdd", preset: p.name }) })) },
  ]);
</script>

{#if list}
  {#each list.workflows as w (w.name)}
    <Setting label={w.name} caption={w.state === "invalid" ? w.problem : w.description}>
      <span class="badge {w.state === 'applied' ? 'live' : w.state === 'changed' ? 'warn' : ''}">{STATE_LABEL[w.state]}</span>
      {#if w.state !== "invalid"}<span class="caption secondary">{linkedText(w)}</span>{/if}
      {#if w.state === "not-applied"}
        <button disabled={!!brain.busy} title={busyTitle} onclick={() => (reviewing = w)}>Apply…</button>
      {:else if w.state === "changed"}
        <button disabled={!!brain.busy} title={busyTitle} onclick={() => (reviewing = w)}>Review…</button>
      {/if}
      <MenuButton sections={menu(w)} label="⋯" ariaLabel={`More for ${w.name}`} title={busyTitle} disabled={!!brain.busy || running === w.name} />
    </Setting>
    {#if w.state === "applied"}
      <WorkflowRunRows workflow={w} providers={list.providers} backgroundOn={brain.status?.schedule === "on"} {running} onrunning={(n) => (running = n)} ondone={load} />
    {/if}
  {:else}
    {#if firstPreset}
      <Setting label="No workflows yet" caption={`Start with ${firstPreset.title}: ${firstPreset.description}`}>
        <button disabled={!!brain.busy} title={busyTitle} onclick={() => act("Adding the preset", { action: "workflowAdd", preset: firstPreset.name })}>Add {firstPreset.title}</button>
      </Setting>
    {:else}
      <p class="caption secondary empty">{EMPTY_TEXT}</p>
    {/if}
  {/each}
  {#if actionError}<p class="caption error-text" role="alert">{actionError}</p>{/if}
  <div class="setting-actions">
    {#if menuPresets.length > 0}
      <MenuButton sections={presetMenu} label="Add preset" title={busyTitle} disabled={!!brain.busy} />
    {/if}
    {#if ready.length > 0}
      <button disabled={!!brain.busy} title={busyTitle} onclick={() => (creating = true)}>Create with AI…</button>
    {/if}
    {#if ready.length === 0}<span class="caption secondary">{NO_PROVIDER_TEXT}</span>{/if}
  </div>
{/if}
<!-- The section's footer note, under its last row (DESIGN.md "Settings Row"), as on macOS. -->
<p class="settings-note caption secondary">{SECTION_NOTE}{#if list?.workflows.some((w) => w.state === "applied")} {RUN_NOTE}{/if}</p>

{#if creating}
  <CreateWorkflowDialog providers={ready} existing={(list?.workflows ?? []).map((w) => w.name)} onclose={() => (creating = false)} ondone={load} />
{/if}

{#if reviewing}
  <WorkflowReviewDialog workflow={reviewing} onclose={() => (reviewing = null)} ondone={load} />
{/if}

<style>
  .badge.warn {
    color: var(--amber-text);
    background: color-mix(in srgb, var(--amber) 18%, transparent);
  }
  .empty {
    margin: 0 0 8px;
  }
  .error-text {
    margin: 6px 0 0;
    color: var(--red-text);
  }
</style>
