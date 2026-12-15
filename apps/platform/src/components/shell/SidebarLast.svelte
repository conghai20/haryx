<script lang="ts">
  // The account read most recently, small, above the person at the foot of the sidebar: on every
  // section it says who is in use and how full, and opens that account's sheet.
  import Mascot from "../Mascot.svelte";
  import TideStaff from "../TideStaff.svelte";
  import { clock } from "../../lib/clock.svelte";
  import { ago, fillOf, isStale, type AccountOverview } from "../../lib/overview";

  let { last, onOpen }: { last: AccountOverview; onOpen: (id: string) => void } = $props();

  const r = $derived(last.reading!);
  const stale = $derived(isStale(r.at, clock.now));
  const pct = (v: number | null) => (v === null ? "—" : `${Math.round(v)}%`);
  const tone = (v: number | null) => (stale ? "text-ink-3" : fillOf(v) === "red" ? "text-red-text" : fillOf(v) === "amber" ? "text-amber-text" : "text-ink");
</script>

<button
  class="bg-panel border-panel-edge hover:border-rule-strong group grid w-full gap-2.5 rounded-2xl border p-3 text-left shadow-(--panel-lift) transition-colors"
  onclick={() => onOpen(last.id)}
  aria-label="Used last: {last.title}. 5-hour window {pct(r.fiveHourPct)}, week {pct(r.sevenDayPct)}, read {ago(r.at, clock.now)}{stale ? ', stale' : ''}. Open details."
>
  <span class="flex min-w-0 items-center gap-2.5">
    <Mascot style={last.mascot} class="size-7 shrink-0" />
    <span class="min-w-0 flex-1">
      <span class="text-ink-3 flex items-center gap-1.5 text-[11px] font-medium">
        <span class="size-1.5 rounded-full {stale ? 'bg-ink-3' : 'bg-live'}" aria-hidden="true"></span>Used last
      </span>
      <span class="block truncate text-[13px] font-semibold">{last.title}</span>
    </span>
    <span class="figure text-lg {tone(r.fiveHourPct)}">{pct(r.fiveHourPct)}</span>
  </span>
  <TideStaff pct={r.fiveHourPct} size="sm" live={!stale} label="5-hour window, {pct(r.fiveHourPct)}" />
  <span class="text-ink-3 flex justify-between text-[11px]">
    <span>Week <span class={tone(r.sevenDayPct)}>{pct(r.sevenDayPct)}</span></span>
    <span>{ago(r.at, clock.now)}</span>
  </span>
</button>
