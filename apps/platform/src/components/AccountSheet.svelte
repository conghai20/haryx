<script lang="ts">
  // One account in full, in a sheet that slides in from the side: identity and settings, the newest readings with where and
  // when they were taken, the week's tide, the machines that use it and this month's tokens.
  import * as Sheet from "$lib/components/ui/sheet/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { shortTokens } from "@win/lib/usage";
  import TideStaff from "./TideStaff.svelte";
  import Mascot from "./Mascot.svelte";
  import WeekTide from "./WeekTide.svelte";
  import { clock } from "../lib/clock.svelte";
  import { ago, fillOf, isStale, type AccountOverview } from "../lib/overview";
  import { aggregate, monthsOf, normEmail } from "../lib/usagestats";
  import { machineName, vault } from "../lib/vault.svelte";

  // isLast: the account read most recently, whose staffs fill cyan while its reading is fresh.
  let { account, isLast = false, onClose }: { account: AccountOverview | null; isLast?: boolean; onClose: () => void } = $props();

  // What the sheet shows: it outlives `account` while the sheet slides out, and is dropped after.
  let shown = $state.raw<AccountOverview | null>(null);
  $effect.pre(() => {
    if (account) shown = account;
  });

  const pct = (v: number | null) => (v === null ? "No reading" : `${Math.round(v)}%`);
  const tone = (v: number | null, stale = false) => (stale ? "text-ink-3" : fillOf(v) === "red" ? "text-red-text" : fillOf(v) === "amber" ? "text-amber-text" : "");
  const month = $derived(vault.synced ? (monthsOf(vault.synced.usage)[0] ?? null) : null);
  const tokens = $derived.by(() => {
    if (!shown?.account || !vault.synced || !month) return null;
    const email = normEmail(shown.account.email);
    return aggregate(vault.synced.usage, month).find((u) => u.account === email)?.total ?? 0;
  });
  const monthLabel = (m: string) => new Date(`${m}-01T00:00:00`).toLocaleDateString(undefined, { month: "long" });
</script>

<Sheet.Root open={account !== null} onOpenChange={(open) => { if (!open) onClose(); }} onOpenChangeComplete={(open) => { if (!open) shown = null; }}>
  <Sheet.Content side="right" class="bg-background w-full gap-0 overflow-y-auto p-0 sm:max-w-md">
    {#if shown}
      {@const a = shown}
      {@const r = a.reading}
      <Sheet.Header class="border-rule border-b px-6 pt-8 pr-14 pb-6 sm:px-8 sm:pr-14">
        <Mascot style={a.mascot} class="mb-3 size-14" />
        <Sheet.Title class="figure text-[40px] break-words">{a.title}</Sheet.Title>
        <Sheet.Description class="text-ink-2 break-all">{a.detail || (a.account ? "No organization" : a.providerName)}</Sheet.Description>
        <p class="text-ink-3 mt-2 text-sm">
          {(a.account
            ? [a.providerName, a.account.organizationName, a.account.priority !== null ? `Switch order ${a.account.priority}` : "No switch order set", a.account.disabled ? "Held out of rotation" : ""]
            : [a.providerName]
          ).filter(Boolean).join(" · ")}
        </p>
      </Sheet.Header>

      <div class="grid gap-8 px-6 py-8 sm:px-8">
        {#if r}
          {@const stale = isStale(r.at, clock.now)}
          <section class="grid gap-6" aria-labelledby="sheet-readings">
            <h3 id="sheet-readings" class="sr-only">Newest readings</h3>
            <div class="grid gap-2">
              <div class="flex items-baseline justify-between"><span class="text-ink-2 text-sm">5-hour window</span><span class="figure text-[32px] {tone(r.fiveHourPct, stale)}">{pct(r.fiveHourPct)}</span></div>
              <TideStaff pct={r.fiveHourPct} size="lg" live={isLast && !stale} label="5-hour window, {pct(r.fiveHourPct)}" />
            </div>
            <div class="grid gap-2">
              <div class="flex items-baseline justify-between"><span class="text-ink-2 text-sm">Week</span><span class="figure text-[32px] {tone(r.sevenDayPct, stale)}">{pct(r.sevenDayPct)}</span></div>
              <TideStaff pct={r.sevenDayPct} size="md" live={isLast && !stale} label="Week, {pct(r.sevenDayPct)}" />
            </div>
            <p class="text-ink-3 text-sm">{#if stale}<span class="text-ink-2 font-medium">Stale</span> · read{:else}Read{/if} <time datetime={new Date(r.at * 1000).toISOString()}>{ago(r.at, clock.now)}</time> on {machineName(r.machineId, vault.machines)}.</p>
          </section>
        {:else if a.account}
          <p class="text-ink-2">No machine has synced a reading for this account yet.</p>
        {:else}
          <p class="text-ink-2">Readings and tokens sync for Claude accounts only.</p>
        {/if}

        {#if a.account}
        <section class="grid gap-3" aria-labelledby="sheet-week">
          <h3 id="sheet-week" class="text-sm font-semibold">Last 7 days</h3>
          {#if a.week.length >= 2}
            <WeekTide points={a.week} now={clock.now} height={64} label="Week readings over the last 7 days" />
            <div class="text-ink-3 flex justify-between text-xs"><span>7 days ago</span><span>Now</span></div>
          {:else}
            <p class="text-ink-3 text-sm">Not enough weekly readings in the last 7 days to draw the week.</p>
          {/if}
        </section>
        {/if}

        <section class="grid gap-3" aria-labelledby="sheet-machines">
          <h3 id="sheet-machines" class="text-sm font-semibold">Machines</h3>
          {#if a.machineIds.length}
            <ul class="border-rule border-b">
              {#each a.machineIds as id (id)}
                <li class="border-rule flex justify-between gap-4 border-t py-3 text-sm">
                  <span>{machineName(id, vault.machines)}</span>
                  {#if a.signedOutIds.includes(id)}<span class="text-ink-3">signed out</span>{:else if r?.machineId === id}<span class="text-ink-3">newest reading</span>{/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="text-ink-3 text-sm">No machine has listed this account yet. Machines list their accounts after a sync with the newest HaryX.</p>
          {/if}
        </section>

        {#if tokens !== null && month}
          <section class="grid gap-3" aria-labelledby="sheet-tokens">
            <h3 id="sheet-tokens" class="text-sm font-semibold">Tokens in {monthLabel(month)}</h3>
            <p class="figure text-[32px]" title={tokens.toLocaleString()}>{shortTokens(tokens)}</p>
            <div><Button variant="outline" href="#usage" onclick={onClose}>Open usage</Button></div>
          </section>
        {/if}
      </div>
    {/if}
  </Sheet.Content>
</Sheet.Root>
