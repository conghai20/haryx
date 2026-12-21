<script lang="ts">
  // An applied workflow's run rows under its row: Run now (read-only; the answer is saved as a
  // note in inbox/, cancellable as generate is) and when it runs by itself during the background
  // sync. Same layout and words as macOS.
  import { onDestroy } from "svelte";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { BUSY_TITLE, elapsedText, type Workflow, type WorkflowProvider } from "../lib/brainWorkflows";
  import {
    CHOOSE_PROVIDER,
    MAX_HOURS,
    MIN_HOURS,
    NEEDS_BACKGROUND_SYNC,
    WEEKDAYS,
    dayName,
    lastRunLine,
    parseRunNote,
    savedText,
    scheduleChanged,
    scheduleLine,
    scheduleWhen,
    type Repeat,
    type Weekday,
  } from "../lib/brainWorkflowRuns";

  let {
    workflow,
    providers,
    backgroundOn,
    running,
    onrunning,
    ondone,
  }: {
    workflow: Workflow;
    providers: WorkflowProvider[];
    backgroundOn: boolean;
    /** The workflow whose run is going on this page, if any: one at a time. */
    running: string | null;
    onrunning: (name: string | null) => void;
    ondone: () => unknown;
  } = $props();

  const DEFAULT_TIME = "08:00";
  const DEFAULT_HOURS = 6;
  const id = $derived(`wf-${workflow.name}`);
  const ready = $derived(providers.filter((p) => p.ready));
  const titleOf = (pid: string): string => providers.find((p) => p.id === pid)?.title ?? pid;
  const saved = $derived(workflow.schedule);

  // The schedule control's choice; reset to the saved schedule each time it changes.
  let repeat = $state<Repeat | "off">("off");
  let provider = $state("");
  let at = $state(DEFAULT_TIME);
  let day = $state<Weekday>("mon");
  let hours = $state(DEFAULT_HOURS);
  $effect(() => {
    repeat = saved?.repeat ?? "off";
    provider = saved?.provider ?? ready[0]?.id ?? "";
    at = saved?.time ?? DEFAULT_TIME;
    day = saved?.weekday ?? "mon";
    hours = saved?.hours ?? DEFAULT_HOURS;
  });
  const when = $derived(scheduleWhen(repeat, provider, at, day, Number(hours)));
  const dirty = $derived(when !== "invalid" && scheduleChanged(saved, when));

  // Run now: the schedule's provider, else the one chosen here.
  // svelte-ignore state_referenced_locally
  let runProvider = $state(ready[0]?.id ?? "");
  const runWith = $derived(saved?.provider ?? (ready.some((p) => p.id === runProvider) ? runProvider : ""));
  const isRunning = $derived(running === workflow.name);
  let savedNote = $state<string | null>(null);
  let error = $state<string | null>(null);
  let cancelled = false;
  let elapsed = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;

  function stopTimer() {
    clearInterval(timer);
    timer = undefined;
  }
  onDestroy(stopTimer);

  async function runNow() {
    if (running || !runWith) return;
    onrunning(workflow.name);
    savedNote = error = null;
    cancelled = false;
    elapsed = 0;
    timer = setInterval(() => (elapsed += 1), 1000);
    try {
      const note = parseRunNote(await api.brain({ action: "workflowRun", name: workflow.name, provider: runWith }));
      savedNote = note;
    } catch (e) {
      if (!cancelled) error = e instanceof Error ? e.message : String(e);
    } finally {
      stopTimer();
      onrunning(null);
      await ondone();
    }
  }

  function cancel() {
    cancelled = true;
    void api.brainWorkflowRunCancel();
  }

  async function save() {
    if (when === "invalid") return;
    savedNote = error = null;
    const label = when ? "Scheduling the workflow" : "Turning off the schedule";
    if (!(await brain.run(label, { action: "workflowSchedule", name: workflow.name, schedule: when }))) error = brain.error;
    await ondone();
  }
</script>

<div class="setting indent">
  <span class="setting-words">
    <span>Run</span>
    <span class="caption">{saved ? scheduleLine(saved, titleOf(saved.provider), workflow.nextRun) : "Not scheduled"}</span>
    {#if workflow.lastRun}<span class="caption">{lastRunLine(workflow.lastRun)}</span>{/if}
    {#if saved && !backgroundOn}<span class="caption warn-text">{NEEDS_BACKGROUND_SYNC}</span>{/if}
  </span>
  <span class="setting-control">
    {#if isRunning}
      <span class="caption secondary" role="status"><progress aria-label="Running"></progress> {titleOf(runWith)} is running… {elapsedText(elapsed)}</span>
      <button onclick={cancel}>Cancel</button>
    {:else}
      {#if !saved && ready.length > 1}
        <select bind:value={runProvider} aria-label={`Provider to run ${workflow.name} with`} disabled={!!running}>
          {#each ready as p (p.id)}<option value={p.id}>{p.title}</option>{/each}
        </select>
      {/if}
      <button disabled={!!running || !runWith} title={!runWith ? CHOOSE_PROVIDER : running ? BUSY_TITLE : undefined} onclick={runNow}>Run now</button>
    {/if}
  </span>
</div>

<div class="setting indent">
  <label for={`${id}-repeat`}>Schedule</label>
  <span class="setting-control">
    <select id={`${id}-repeat`} bind:value={repeat} disabled={!!brain.busy}>
      <option value="off">Off</option>
      <option value="daily">Every day</option>
      <option value="weekly">Every week</option>
      <option value="hours">Every N hours</option>
    </select>
    {#if repeat === "weekly"}
      <select bind:value={day} aria-label="Day" disabled={!!brain.busy}>
        {#each WEEKDAYS as d (d)}<option value={d}>{dayName(d)}</option>{/each}
      </select>
    {/if}
    {#if repeat === "daily" || repeat === "weekly"}
      <span class="caption secondary">at</span>
      <input type="time" bind:value={at} aria-label="Time" required disabled={!!brain.busy} />
    {:else if repeat === "hours"}
      <input class="hours" type="number" min={MIN_HOURS} max={MAX_HOURS} step="1" bind:value={hours} aria-label="Hours" disabled={!!brain.busy} />
      <span class="caption secondary">hours</span>
    {/if}
    {#if repeat !== "off"}
      <select bind:value={provider} aria-label="Provider" disabled={!!brain.busy}>
        {#if provider && !ready.some((p) => p.id === provider)}<option value={provider}>{titleOf(provider)}</option>{/if}
        {#each ready as p (p.id)}<option value={p.id}>{p.title}</option>{/each}
      </select>
    {/if}
    {#if dirty}
      <button class="primary" disabled={!!brain.busy} title={brain.busy ? BUSY_TITLE : undefined} onclick={save}>Save</button>
    {/if}
  </span>
</div>

{#if savedNote}
  {@const note = savedNote}
  <p class="caption secondary line" role="status">{savedText(note)} <button class="plain" onclick={() => brain.openNote(note)}>Open in Obsidian</button></p>
{/if}
{#if error}<p class="caption error-text line" role="alert">{error}</p>{/if}

<style>
  .line {
    margin: 0;
    padding: 0 0 8px 24px;
  }
  .error-text {
    color: var(--red-text);
  }
  .warn-text {
    color: var(--amber-text);
  }
  .hours {
    width: 4.5em;
  }
</style>
