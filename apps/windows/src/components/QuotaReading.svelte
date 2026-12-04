<script lang="ts">
  // An Antigravity account's quota read like Claude's tide (macOS AntigravityReading): the window with
  // the least left as the large figure, its reset clock and a bar of what is left; then every other
  // window on a quieter line. `all` names each window's model group; `compact` shows the least-left
  // window alone (a closed sign-in card).
  import { percentLeft, quotaTier, resetLabel, resetsIn, tightest, windowLabel, type AccountQuota } from "../lib/antigravity";
  import { store } from "../lib/store.svelte";

  let {
    usage,
    loading,
    size = 28,
    all = false,
    compact = false,
  }: { usage: AccountQuota | undefined; loading: boolean; size?: number; all?: boolean; compact?: boolean } = $props();

  let lead = $derived(tightest(usage?.quota));
  let rest = $derived(compact ? [] : (usage?.quota ?? []).filter((q) => q !== lead));
  let tierOf = $derived(quotaTier(lead));
</script>

{#if lead}
  <div class="reading" aria-label="{percentLeft(lead)} percent of the {windowLabel(lead.window).toLowerCase()} window left">
    <div class="figure-row">
      <span class="display figure" style:font-size="{size}px" class:warn={tierOf === "warn"} class:limit={tierOf === "limit"}
        >{percentLeft(lead)}%</span
      >
      <span class="caption secondary">left of {windowLabel(lead.window).toLowerCase()}{size > 30 ? " window" : ""}</span>
      <span class="spacer"></span>
      {#if resetLabel(lead.resetTime)}<span class="clock display" class:big={size > 30}>{resetLabel(lead.resetTime)}</span>{/if}
    </div>
    <span class="track" style:height="{size > 30 ? 6 : 5}px" aria-hidden="true"
      ><span class="fill" class:warn={tierOf === "warn"} class:limit={tierOf === "limit"} style:width="{percentLeft(lead)}%"></span></span
    >
    <div class="caption tertiary line truncate">
      {all ? `${lead.group} · ` : ""}{resetsIn(lead.resetTime, store.now) ?? "starts on first use"}
    </div>
    {#each rest as q, i (i)}
      <div class="caption line other">
        <span class="truncate">{all ? `${q.group} · ` : ""}{windowLabel(q.window)}</span>
        <span class="track thin" aria-hidden="true"
          ><span class="fill" class:warn={quotaTier(q) === "warn"} class:limit={quotaTier(q) === "limit"} style:width="{percentLeft(q)}%"></span></span
        >
        <span class:warn-text={quotaTier(q) !== "ok"}>{percentLeft(q)}% left</span>
      </div>
    {/each}
  </div>
{:else if usage?.error}
  <p class="caption tertiary truncate" title={usage.error}>Quota: {usage.error}</p>
{:else if loading}
  <p class="caption tertiary" role="status">Reading quota…</p>
{/if}

<style>
  .reading {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .figure-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    white-space: nowrap;
    margin: 2px 0;
  }
  .spacer {
    flex: 1;
  }
  .clock {
    font-size: 13px;
    font-weight: 500;
    color: var(--label-2);
  }
  .clock.big {
    font-size: 18px;
  }
  .figure.warn,
  .warn-text {
    color: var(--amber);
  }
  .figure.limit {
    color: var(--red);
  }
  .track {
    display: block;
    border-radius: var(--radius-staff);
    background: var(--track);
    overflow: hidden;
  }
  .track.thin {
    height: 3px;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--cyan);
  }
  .fill.warn {
    background: var(--amber);
  }
  .fill.limit {
    background: var(--red);
  }
  .line {
    margin: 0;
  }
  .other {
    display: grid;
    grid-template-columns: minmax(0, auto) minmax(40px, 1fr) auto;
    align-items: center;
    gap: 8px;
  }
  p {
    margin: 0;
  }
</style>
