<script lang="ts">
  // The page the console opens on: the account used last beside this week's tide of every account,
  // then the accounts that need a look (85%+ or stale), with the full list a click away. Until the synced data is open, the Gate stands in its place.
  import SyncGate from "../components/SyncGate.svelte";
  import State from "../components/State.svelte";
  import LastUsed from "../components/LastUsed.svelte";
  import WeekChart from "../components/WeekChart.svelte";
  import AccountRows from "../components/AccountRows.svelte";
  import { clock } from "../lib/clock.svelte";
  import { needsAttention, type Overview } from "../lib/overview";

  let { view, onOpen }: { view: Overview | null; onOpen: (id: string) => void } = $props();
  const attention = $derived(view ? needsAttention(view, clock.now) : []);
</script>

<SyncGate>
  {#snippet children()}
    {#if !view || view.accounts.length === 0}
      <State kind="empty" title="No synced accounts yet" detail="Accounts appear here after a Mac or PC with Sync turned on runs a sync." />
    {:else}
      <div class="grid gap-4 xl:grid-cols-[minmax(22rem,0.85fr)_minmax(0,1.6fr)] xl:gap-5">
        {#if view.lastUsed?.reading}
          <LastUsed last={view.lastUsed} {onOpen} />
        {:else}
          <section class="panel p-8">
            <h2 class="figure text-3xl">No readings yet.</h2>
            <p class="text-ink-2 mt-3">{view.accounts.length} synced {view.accounts.length === 1 ? "account" : "accounts"}, but no machine has synced a quota reading yet. Readings arrive when a Mac or PC with Sync on runs a sync.</p>
          </section>
        {/if}
        <WeekChart {view} {onOpen} />
      </div>

      <section class="panel mt-4 px-2 pt-5 pb-2 sm:px-3 xl:mt-5" aria-labelledby="attention">
        <div class="mb-2 flex items-baseline justify-between gap-4 px-4 sm:px-5">
          <h2 id="attention" class="text-[15px] font-semibold">Needs attention <span class="text-ink-3 ml-1 font-normal tabular-nums">{attention.length}</span></h2>
          <a href="#accounts" class="text-ink-3 hover:text-ink text-xs font-medium">All {view.accounts.length} accounts &rarr;</a>
        </div>
        {#if attention.length}
          <AccountRows view={{ ...view, accounts: attention }} {onOpen} filter={false} />
        {:else}
          <p class="text-ink-2 px-4 pt-1 pb-4 text-sm sm:px-5">Every account is under 85% and read in the last day.</p>
        {/if}
      </section>
    {/if}
  {/snippet}
</SyncGate>
