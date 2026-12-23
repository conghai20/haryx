<script lang="ts">
  // Every account of every tool as one row inside its panel: name, newest 5-hour reading, the week's tide,
  // the machines that use it. A row opens the account's sheet. `filter` off hides the filter field
  // (the Overview's list; Accounts keeps it).
  import { Input } from "$lib/components/ui/input/index.js";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Mascot from "./Mascot.svelte";
  import TideStaff from "./TideStaff.svelte";
  import WeekTide from "./WeekTide.svelte";
  import { clock } from "../lib/clock.svelte";
  import { ago, fillOf, isStale, type Overview } from "../lib/overview";
  import { machineName, vault } from "../lib/vault.svelte";

  let { view, onOpen, filter = true }: { view: Overview; onOpen: (id: string) => void; filter?: boolean } = $props();

  /** A filter appears once the list no longer fits a glance. */
  const FILTER_FROM = 7;
  let query = $state("");
  const shown = $derived(
    query.trim()
      ? view.accounts.filter((a) => `${a.title} ${a.detail} ${a.providerName} ${a.account?.email ?? ""} ${a.account?.organizationName ?? ""}`.toLowerCase().includes(query.trim().toLowerCase()))
      : view.accounts,
  );
  const pct = (v: number | null) => (v === null ? "—" : `${Math.round(v)}%`);
  const tone = (v: number | null, stale = false) => (stale ? "text-ink-3" : fillOf(v) === "red" ? "text-red-text" : fillOf(v) === "amber" ? "text-amber-text" : "");
  const spoken = (v: number | null) => (v === null ? "no reading" : `${Math.round(v)}%`);
  const machinesText = (ids: string[]) =>
    ids.length === 0 ? "No machine listed" : ids.length <= 2 ? ids.map((id) => machineName(id, vault.machines)).join(", ") : `${ids.length} machines`;
</script>

{#if filter && view.accounts.length >= FILTER_FROM}
  <div class="mb-3 max-w-sm px-2 sm:px-3">
    <label for="account-filter" class="sr-only">Filter accounts</label>
    <Input id="account-filter" type="search" placeholder="Filter by name, email or tool" bind:value={query} />
  </div>
{/if}

{#if shown.length === 0}
  <p class="text-ink-2 px-4 py-10 sm:px-5">No account matches “{query}”.</p>
{:else}
  <div class="text-ink-3 hidden grid-cols-[minmax(0,1.4fr)_minmax(9rem,1fr)_minmax(8rem,1fr)_minmax(0,0.9fr)_1rem] gap-6 px-4 pt-1 pb-2.5 text-xs font-medium sm:px-5 xl:grid" aria-hidden="true">
    <span>Account</span><span>5-hour</span><span>Last 7 days</span><span>Machines</span><span></span>
  </div>
  <ul class="divide-rule grid divide-y">
    {#each shown as a (a.id)}
      {@const r = a.reading}
      {@const isLast = view.lastUsed?.id === a.id}
      {@const stale = r ? isStale(r.at, clock.now) : false}
      <li class="py-1">
        <button
          class="group hover:bg-secondary focus-visible:bg-secondary grid w-full grid-cols-[minmax(0,1fr)_auto_1rem] items-center gap-x-4 gap-y-1.5 rounded-xl px-4 py-3.5 text-left transition-colors sm:px-5 sm:py-4 xl:grid-cols-[minmax(0,1.4fr)_minmax(9rem,1fr)_minmax(8rem,1fr)_minmax(0,0.9fr)_1rem] xl:gap-6"
          onclick={() => onOpen(a.id)}
          aria-label={a.title}
          aria-describedby="acct-{a.id}"
        >
          <!-- Only Claude has readings; without them the name takes their room on narrow screens. -->
          <span class="flex min-w-0 items-start gap-3 {a.account ? '' : 'max-xl:col-span-2'}">
            <Mascot style={a.mascot} class="mt-0.5 size-9" />
            <span class="min-w-0">
            <span class="flex items-center gap-2 text-[15px] font-semibold">
              {#if isLast}<span class="bg-live size-2 shrink-0 rounded-full" aria-hidden="true"></span>{/if}
              <span class="max-sm:[overflow-wrap:anywhere] sm:truncate">{a.title}</span>
            </span>
            <span class="text-ink-3 mt-0.5 block text-sm max-sm:[overflow-wrap:anywhere] sm:truncate"><span class="text-ink-2 font-medium">{a.providerName}</span>{a.detail ? ` · ${a.detail}` : ""}</span>
            {#if a.signedOutIds.length}<span class="text-ink-2 mt-1 block text-sm">Signed out on {machinesText(a.signedOutIds)}</span>{/if}
            {#if a.account?.disabled}<span class="text-ink-2 mt-1 block text-sm">Held out of rotation</span>{/if}
            </span>
          </span>

          <span class="col-start-2 row-start-1 grid min-w-[6.5rem] gap-2 xl:col-start-auto xl:row-start-auto {a.account ? '' : 'max-xl:hidden'}">
            <span class="flex items-baseline justify-end gap-2 xl:justify-start">
              <span class="figure text-[24px] {tone(r?.fiveHourPct ?? null, stale)}">{pct(r?.fiveHourPct ?? null)}</span>
              <span class="text-ink-3 text-xs xl:hidden">5h</span>
            </span>
            {#if a.account}<TideStaff pct={r?.fiveHourPct ?? null} live={isLast && !stale} label="5-hour window, {pct(r?.fiveHourPct ?? null)}" />{/if}
          </span>

          <span class="col-span-2 grid gap-1.5 xl:col-span-1 {a.account ? '' : 'max-xl:hidden'}">
            <span class="flex items-baseline justify-between gap-2 text-sm">
              <span class="text-ink-3 hidden sm:inline xl:hidden">Last 7 days</span>
              <span class="font-medium {tone(r?.sevenDayPct ?? null, stale)}">{!a.account ? "—" : r?.sevenDayPct == null ? "No week reading" : `Week ${pct(r.sevenDayPct)}`}</span>
            </span>
            {#if a.account}<span class="hidden sm:block"><WeekTide points={a.week} now={clock.now} label="Week readings over the last 7 days, now {pct(r?.sevenDayPct ?? null)}" /></span>{/if}
          </span>

          <span class="text-ink-2 col-span-2 hidden text-sm sm:block xl:col-span-1">
            {machinesText(a.machineIds)}
            {#if r}<span class="text-ink-3 block text-xs">{#if stale}<span class="text-ink-2 font-medium">Stale</span> · {/if}read {ago(r.at, clock.now)}</span>{/if}
          </span>

          <ChevronRight class="text-ink-3 group-hover:text-ink col-start-3 row-start-1 size-4 transition-transform group-hover:translate-x-0.5 xl:col-start-auto xl:row-start-auto" aria-hidden="true" />
        </button>
        <span id="acct-{a.id}" class="sr-only">
          {a.providerName}. {a.detail ? `${a.detail}.` : ""}
          {#if a.account}{isLast ? "Used last. " : ""}{a.account.disabled ? "Held out of rotation. " : ""}5-hour window {spoken(r?.fiveHourPct ?? null)}, week {spoken(r?.sevenDayPct ?? null)}.{/if}
          {a.machineIds.length ? `On ${machinesText(a.machineIds)}.` : "No machine listed."}
          {a.signedOutIds.length ? `Signed out on ${machinesText(a.signedOutIds)}.` : ""}
          {r ? `Read ${ago(r.at, clock.now)}${stale ? ", stale" : ""}.` : ""}
        </span>
      </li>
    {/each}
  </ul>
{/if}
