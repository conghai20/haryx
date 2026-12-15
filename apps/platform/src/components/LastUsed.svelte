<script lang="ts">
  // The Overview's lead panel: the account read most recently, at display size, with its 5-hour
  // window and week. Every figure says when and on which machine it was read: synced readings are
  // history, never live.
  import Mascot from "./Mascot.svelte";
  import TideStaff from "./TideStaff.svelte";
  import { clock } from "../lib/clock.svelte";
  import { ago, breakable, fillOf, isStale, splitEmail, type AccountOverview } from "../lib/overview";
  import { syncLock } from "../lib/synclock";
  import { countUp } from "../lib/motion";
  import { machineName, vault } from "../lib/vault.svelte";

  let { last, onOpen }: { last: AccountOverview; onOpen: (id: string) => void } = $props();

  const r = $derived(last.reading!);
  const email = $derived(splitEmail(last.title));
  const stale = $derived(isStale(r.at, clock.now));
  const pct = (v: number | null) => (v === null ? "No reading" : `${Math.round(v)}%`);
  const tone = (v: number | null) => (stale ? "text-ink-3" : fillOf(v) === "red" ? "text-red-text" : fillOf(v) === "amber" ? "text-amber-text" : "");
</script>

<section class="panel flex flex-col p-6 sm:p-8" aria-labelledby="last-used">
  <div class="flex items-start justify-between gap-4">
    <span class="text-ink-3 inline-flex items-center gap-2 text-xs font-medium">
      <span class="size-2 rounded-full {stale ? 'bg-ink-3' : 'bg-live'}" aria-hidden="true"></span>{stale ? "Used last · stale" : "Used last"}
    </span>
    <Mascot style={last.mascot} class="-mt-1 size-11" />
  </div>

  <h2 id="last-used" class="figure mt-3">
    <button class="hover:text-ink-2 line-clamp-2 w-full text-left text-[clamp(2rem,3.6vw,3rem)] leading-[1.04] transition-colors" onclick={() => onOpen(last.id)} aria-describedby="last-summary">{#each breakable(email ? email.local : last.title) as part, k (k)}<wbr />{part}{/each}{#if email}<span class="sr-only">{email.domain}</span>{/if}</button>
  </h2>
  <span id="last-summary" class="sr-only">5-hour window {pct(r.fiveHourPct)}, week {pct(r.sevenDayPct)}, read {ago(r.at, clock.now)}{stale ? ", stale" : ""}. Opens the account's details.</span>
  <p class="text-ink-2 mt-1.5 truncate">{email ? email.domain : last.account.alias ? last.account.email : last.account.organizationName}</p>

  <dl class="mt-8 grid grid-cols-2 gap-x-6 gap-y-3">
    <div class="grid content-start gap-2.5">
      <dt class="text-ink-3 text-xs font-medium">5-hour window</dt>
      <dd class="figure {r.fiveHourPct === null ? 'text-ink-3 text-lg' : 'text-[clamp(2.5rem,3.8vw,3.25rem)]'} leading-none tabular-nums {tone(r.fiveHourPct)}" use:countUp={r.fiveHourPct}>{pct(r.fiveHourPct)}</dd>
      <dd><TideStaff pct={r.fiveHourPct} size="lg" live={!stale} label="5-hour window, {pct(r.fiveHourPct)}" /></dd>
    </div>
    <div class="grid content-start gap-2.5">
      <dt class="text-ink-3 text-xs font-medium">Week</dt>
      <dd class="figure {r.sevenDayPct === null ? 'text-ink-3 text-lg' : 'text-[clamp(2.5rem,3.8vw,3.25rem)]'} leading-none tabular-nums {tone(r.sevenDayPct)}" use:countUp={r.sevenDayPct}>{pct(r.sevenDayPct)}</dd>
      <dd><TideStaff pct={r.sevenDayPct} size="lg" label="Week, {pct(r.sevenDayPct)}" /></dd>
    </div>
  </dl>

  <div class="min-h-8 flex-1" aria-hidden="true"></div>
  <div class="border-rule text-ink-3 flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t pt-4 text-[13px]">
    <span>Read <time datetime={new Date(r.at * 1000).toISOString()}>{ago(r.at, clock.now)}</time> on {machineName(r.machineId, vault.machines)}</span>
    <span role="status">Unlocked here · <button class="text-ink hover:text-live-text font-medium underline underline-offset-3" onclick={() => syncLock.lock()}>Lock now</button></span>
  </div>
</section>
