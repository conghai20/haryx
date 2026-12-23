<script lang="ts">
  import SyncGate from "../components/SyncGate.svelte";
  import State from "../components/State.svelte";
  import AccountRows from "../components/AccountRows.svelte";
  import type { Overview } from "../lib/overview";
  import { isGranted } from "../lib/consents";
  import { vault } from "../lib/vault.svelte";

  let { view, onOpen }: { view: Overview | null; onOpen: (id: string) => void } = $props();
</script>

<SyncGate>
  {#snippet children()}
    {#if !view || view.accounts.length === 0}
      <State kind="empty" title="No synced accounts yet" detail="Accounts appear here after a Mac or PC with Sync turned on runs a sync." />
    {:else}
      <section class="panel px-2 pt-5 pb-2 sm:px-3" aria-label="Accounts">
        <AccountRows {view} {onOpen} />
      </section>
      <p class="text-ink-3 mt-4 max-w-2xl px-1 text-sm">
        5-hour is how much of Claude's rolling 5-hour limit an account had used; week, its 7-day limit.
        Readings are the newest your machines synced, not live, and sync for Claude accounts only.
        A machine lists its Codex, Gemini and other tools' accounts here after it syncs with the newest HaryX.
        {#if vault.consents && !isGranted(vault.consents, "machines")}Machine names show when Machines is on in the <a href="#privacy" class="text-live-text">Privacy center</a>.{:else if vault.machinesFailed}Machine names did not load, so ids stand in.{/if}
        Sign-in tokens sync encrypted and are never shown here.
      </p>
    {/if}
  {/snippet}
</SyncGate>
