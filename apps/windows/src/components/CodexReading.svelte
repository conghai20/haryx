<script lang="ts">
  // A Codex account's 5-hour and weekly readings, as Claude's cards draw them: percent used, a Tide
  // Staff with the expected-pace tick, when it resets and the forecast ("Runs out Tue 14:00, before
  // the reset"). API keys have no limits; a ChatGPT account with no reading yet says so.
  import { FIVE_HOUR_S, SEVEN_DAY_S, pctLabel, runOutLabel, tier } from "../lib/tide";
  import { asUsageWindow, forecastLine, resetsIn, sourceLabel, type CodexAccount } from "../lib/codex";
  import TideStaff from "./TideStaff.svelte";

  let { account: a, now, compact = false }: { account: CodexAccount; now: number; compact?: boolean } = $props();

  let rows = $derived([
    { label: "5-hour", w: a.usage?.fiveHour ?? null, windowS: FIVE_HOUR_S },
    { label: "Weekly", w: a.usage?.sevenDay ?? null, windowS: SEVEN_DAY_S },
  ]);
  let source = $derived(sourceLabel(a.usage?.fiveHour ?? a.usage?.sevenDay, now));
</script>

{#if a.credential === "api_key"}
  <p class="caption secondary">API keys have no 5-hour or weekly limits; Codex bills them per token.</p>
{:else if !a.signedIn}
  <p class="caption warn-text">Signed out. Sign in again to read its limits.</p>
{:else if !rows.some((r) => r.w?.utilization != null)}
  <p class="caption secondary">No reading yet. Limits show after Codex runs on this account or HaryX next checks.</p>
{:else}
  <div class="reading">
    {#each rows as r (r.label)}
      {@const w = asUsageWindow(r.w)}
      {@const t = tier(w, r.windowS, now)}
      {@const reset = resetsIn(r.w?.resetsAt, now)}
      {@const forecast = forecastLine(r.w, runOutLabel)}
      <div class="row">
        <div class="head">
          <span class="caption secondary">{r.label}</span>
          <span class="num" class:warn-text={t === "warn"} class:limit-text={t === "limit"}>{pctLabel(w?.pct)}</span>
          {#if reset}<span class="caption secondary">resets {reset}</span>{/if}
        </div>
        <TideStaff window={w} windowS={r.windowS} {now} height={compact ? 4 : 5} label="{r.label} usage" />
        {#if forecast && !compact}<span class="caption" class:warn-text={forecast.warn} class:secondary={!forecast.warn}>{forecast.text}</span>{/if}
      </div>
    {/each}
    {#if source && !compact}<span class="caption tertiary">{source}</span>{/if}
  </div>
{/if}

<style>
  p {
    margin: 0;
  }
  .reading {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .num {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    margin-right: auto;
  }
  .warn-text {
    color: var(--amber);
  }
  .limit-text {
    color: var(--red);
  }
</style>
