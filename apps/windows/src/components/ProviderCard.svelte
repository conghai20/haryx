<script lang="ts">
  // A Gemini, Antigravity, Codex (or any feed provider's) account card, laid out and sized as
  // Claude's AccountCard: mascot with its provider badge, name, plan, the Display Card figure of the
  // tightest window with its label, its Tide Staff, the other window as the Week Staff line, a status
  // line and the action row. `live` is the account in use: the wide card above the grid. Every card
  // keeps the same rows whether usage is known or not, so a row of cards stays one height.
  import * as act from "../lib/accountActions";
  import { resetLabel } from "../lib/antigravity";
  import { secondWindow, tideWindow, tightestWindow, windowSeconds, type FeedAccount } from "../lib/feed";
  import { antigravity } from "../lib/antigravity.svelte";
  import { store } from "../lib/store.svelte";
  import { HIGH_PCT, SEVEN_DAY_S, cardWeeklyPace, middleEllipsis, paceLine, pctLabel, tier } from "../lib/tide";
  import { resetsIn } from "../lib/codex";
  import Mascot from "./Mascot.svelte";
  import TideStaff from "./TideStaff.svelte";

  let {
    account: a,
    live = false,
    selected,
    onselect,
  }: { account: FeedAccount; live?: boolean; selected: boolean; onselect: () => void } = $props();

  let lead = $derived(tightestWindow(a.windows) ?? a.windows[0] ?? null);
  let other = $derived(secondWindow(a.windows, lead));
  let leadW = $derived(tideWindow(lead));
  let leadS = $derived(windowSeconds(lead?.kind ?? "") ?? SEVEN_DAY_S);
  let otherW = $derived(tideWindow(other));
  let leadTier = $derived(tier(leadW, leadS, store.now));
  let pace = $derived(lead?.kind === "fiveHour" ? paceLine(leadW, store.now) : null);
  let weekPace = $derived(other?.kind === "sevenDay" ? cardWeeklyPace(otherW, store.now) : null);
  /** Antigravity has no account in use: with "Run picks most quota" on, the one a run starts as. */
  let next = $derived(a.provider === "antigravity" && antigravity.autoSwitch && a.num === antigravity.next);
  let switchLabel = $derived(act.switchLabel(a));
  let signIn = $derived(act.signInLabel(a));

  /** The status line: why there is no reading, or nothing. */
  let note = $derived.by(() => {
    if (!a.signedIn) return { text: "Signed out: sign in again to read its limits", warn: true };
    if (a.disabled) return { text: "Off: held out of rotation", warn: false };
    if (a.credential === "api_key" && a.windows.length === 0) return { text: "API keys have no 5-hour or weekly limits", warn: false };
    if (a.usageError) return { text: a.usageError, warn: false };
    if (a.windows.length === 0) return { text: "No reading yet", warn: false };
    if (lead?.group) return { text: `Closest to its limit: ${lead.group}`, warn: false };
    return null;
  });
  /** A model window's group goes on the status line: beside the figure only its span fits. */
  let leadSpan = $derived(lead ? (lead.group ? (lead.label.split(" · ").pop() ?? lead.label) : lead.label) : "Usage");

  function selectFromCard(e: MouseEvent) {
    if (e.target instanceof Element && e.target.closest("button:not(.hit), a, input, select")) return;
    onselect();
  }

  const run = (task: Promise<unknown>) => void task.catch((e) => store.fail(e, "That didn't work"));
</script>

<!-- Keyboard users select through the .hit button. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<article class="card" class:live class:selected class:off={!a.signedIn || a.disabled} aria-label={a.label} onclick={selectFromCard}>
  <button class="hit" aria-label="Inspect {a.label}"></button>
  <div class="identity">
    <Mascot seed={act.seedOf(a)} mood={act.moodOf(a)} provider={a.provider} size={live ? 96 : 72} />
    <div class="who">
      <div class="name-row">
        <strong class="truncate" title={a.label}>{middleEllipsis(a.label, live ? 40 : 24)}</strong>
        {#if live}<span class="in-use"><span class="dot"></span>In use</span>{/if}
        {#if next}<span class="in-use" title="A run without an account starts as this one"><span class="dot"></span>Next run</span>{/if}
      </div>
      <span class="caption tertiary truncate" title={act.detailOf(a)}>#{a.num}{act.detailOf(a) ? ` · ${act.detailOf(a)}` : ""}</span>
      <div class="badges">
        {#if a.plan}<span class="badge">{a.plan}</span>{/if}
        {#if a.credential === "api_key"}<span class="badge credential">API key</span>{/if}
        {#if a.credential === "vertex"}<span class="badge credential">Vertex</span>{/if}
      </div>
      {#if live}<div class="actions">{@render buttons()}</div>{/if}
    </div>
  </div>

  <div class="reading">
    <div class="figure-row">
      <span class="display figure" class:warn={leadTier === "warn"} class:limit={leadTier === "limit"}>{pctLabel(lead?.pct)}</span>
      <span class="caption secondary truncate" title={lead?.label}>{leadSpan}</span>
      {#if resetLabel(lead?.resetsAt ?? null)}<span class="caption secondary reset">resets {resetLabel(lead?.resetsAt ?? null)}</span>{/if}
    </div>
    <TideStaff window={leadW} windowS={leadS} now={store.now} height={5} label="{lead?.label ?? 'Usage'} usage" off={a.disabled} />
    <div class="caption line">
      {#if pace && pace.text !== "on pace"}<span class:warn-text={pace.warn}>{pace.text}</span>{:else}&nbsp;{/if}
    </div>
    <div class="caption line truncate">
      {#if other}
        <span class:warn-text={(other.pct ?? 0) >= HIGH_PCT}>{other.label} {pctLabel(other.pct)}</span>
        {#if resetsIn(other.resetsAt, store.now)}<span class="tertiary"> · resets {resetsIn(other.resetsAt, store.now)}</span>{/if}
      {:else}&nbsp;{/if}
    </div>
    <TideStaff window={otherW} windowS={windowSeconds(other?.kind ?? "") ?? SEVEN_DAY_S} now={store.now} height={3} label="{other?.label ?? 'Week'} usage" off={a.disabled} />
    <div class="caption line truncate" class:warn-text={weekPace?.warn} class:secondary={!weekPace?.warn}>{weekPace?.text ?? ""}&nbsp;</div>
    <div class="caption note" class:secondary={!note?.warn}>{note?.text ?? ""}&nbsp;</div>
  </div>

  {#if !live}<div class="actions">{@render buttons()}</div>{/if}
</article>

{#snippet buttons()}
  {#if !a.signedIn && signIn}
    <button class="mini sign-in" onclick={() => run(act.signIn(a))}>{signIn}</button>
  {:else if switchLabel}
    <button class="mini" disabled={!!store.busy} onclick={() => run(act.switchTo(a))}>{switchLabel}</button>
  {/if}
  {#if act.canRun(a)}<button class="mini" onclick={() => run(act.runInFolder(a))}>Run in Terminal…</button>{/if}
{/snippet}

<style>
  /* The same box as AccountCard: fill, padding, radius and rows. */
  .card {
    --badge-ring: var(--surface-card);
    position: relative;
    padding: 14px;
    border-radius: var(--radius-card);
    background: var(--fill);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .card.selected {
    --badge-ring: color-mix(in srgb, var(--bg), var(--cyan) 17%);
    background: var(--selected);
  }
  .card.live {
    grid-column: 1 / -1;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 14px 24px;
    padding: 18px;
  }
  .card.live > .identity {
    flex: 1 1 260px;
    max-width: 420px;
    min-width: 0;
  }
  .card.live > .reading {
    flex: 999 1 280px;
    min-width: 0;
  }
  .card.off :global(canvas) {
    opacity: 0.55;
  }
  .hit {
    position: absolute;
    inset: 0;
    background: transparent;
    border-radius: var(--radius-card);
    padding: 0;
  }
  .hit:hover {
    background: transparent;
  }
  .identity,
  .reading,
  .actions {
    position: relative;
  }
  .identity {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }
  .who {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: 13px;
  }
  .live .who strong {
    font-size: 16px;
  }
  .name-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .in-use {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-weight: 600;
    color: var(--label);
  }
  .in-use .dot {
    width: 7px;
    height: 7px;
  }
  .badge.credential {
    color: var(--cyan-text);
    background: color-mix(in srgb, var(--cyan) 18%, transparent);
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
    min-height: 18px;
  }
  .figure-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 2px 0 4px;
    min-width: 0;
  }
  .reset {
    margin-left: auto;
    flex: none;
  }
  .figure {
    font-size: 28px;
    flex: none;
  }
  .live .figure {
    font-size: 44px;
  }
  .figure.warn,
  .warn-text {
    color: var(--amber);
  }
  .figure.limit {
    color: var(--red);
  }
  .line {
    margin-top: 4px;
    min-height: 14px;
  }
  .note {
    color: var(--amber);
    margin-top: 6px;
    min-height: 14px;
  }
  .note.secondary {
    color: var(--label-2);
  }
  .actions {
    margin-top: auto;
    padding-top: 6px;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .actions :global(button) {
    white-space: nowrap;
  }
  .sign-in {
    background: var(--amber);
    color: light-dark(white, #1c1c1c);
  }
</style>
