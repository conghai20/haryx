<script lang="ts">
  // The labelled Tide Staff (DESIGN.md Usage Bar): the window's label and reset on one caption line,
  // then a 5px staff with the % used in a 40px trailing column. In the details panel and the flyout.
  import { resetLabel } from "../lib/antigravity";
  import { tideWindow, windowSeconds, type FeedWindow } from "../lib/feed";
  import { store } from "../lib/store.svelte";
  import { readingCue } from "../lib/limit";
  import { SEVEN_DAY_S, isAheadOfPace, pctLabel, tier } from "../lib/tide";
  import TideStaff from "./TideStaff.svelte";

  let { window: w, label = w.label, off = false }: { window: FeedWindow; label?: string; off?: boolean } = $props();
  let windowS = $derived(windowSeconds(w.kind) ?? SEVEN_DAY_S);
  // The tier in words as well as colour ("near limit", "at limit"), so it reads in high contrast.
  let cue = $derived(readingCue(w.pct, isAheadOfPace(tideWindow(w), windowS, store.now)));
  let cueTier = $derived(tier(tideWindow(w), windowS, store.now));
</script>

<div class="bar">
  <div class="bar-label caption">
    <span class="secondary">{label}{#if cue}<span class="cue" class:warn={cueTier === "warn"} class:limit={cueTier === "limit"}>{" · "}{cue}</span>{/if}</span>
    {#if resetLabel(w.resetsAt)}<span class="tertiary reset">resets {resetLabel(w.resetsAt)}</span>{/if}
  </div>
  <div class="bar-row">
    <TideStaff window={tideWindow(w)} {windowS} now={store.now} height={5} label="{label} usage" {off} />
    <span class="pct">{pctLabel(w.pct)}</span>
  </div>
</div>

<style>
  .bar-label {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-weight: 500;
  }
  .cue.warn {
    color: var(--amber-text);
  }
  .cue.limit {
    color: var(--red-text);
  }
  .reset {
    flex: none;
    white-space: nowrap;
  }
  .bar-row {
    display: grid;
    grid-template-columns: 1fr 40px;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }
  .pct {
    text-align: right;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
</style>
