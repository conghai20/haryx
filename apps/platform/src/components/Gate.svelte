<script lang="ts">
  // What stands between a section and the synced data, in one panel: loading, a failed load, Sync
  // off, the passphrase form, or data that did not decrypt. Every section that needs the synced
  // data shows this same panel in its place, so the way in is always where the visitor is looking.
  import { Button } from "$lib/components/ui/button/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import LockIcon from "@lucide/svelte/icons/lock";
  import UnlockForm from "./UnlockForm.svelte";
  import { syncLock } from "../lib/synclock";
  import { vault } from "../lib/vault.svelte";
</script>

{#if vault.state === "loading" || vault.state === "decoding"}
  <div class="panel grid gap-4 p-8" role="status" aria-label="Loading">
    <Skeleton class="h-9 w-2/5 rounded-xl" />
    <Skeleton class="h-4 w-3/5 rounded-full" />
    <Skeleton class="mt-4 h-2 w-full rounded-full" />
  </div>
{:else}
  <section class="panel relative isolate overflow-hidden px-6 pt-10 pb-8 sm:px-12 sm:pt-14 sm:pb-12">
    <div class="max-w-lg">
      {#if vault.state === "error"}
        <h2 class="figure text-[clamp(1.75rem,3vw,2.5rem)]">Couldn't load your settings.</h2>
        <p class="text-ink-2 mt-3">HaryX didn't answer, so your accounts, usage and profiles can't show yet. Your data is safe; try again in a moment.</p>
        <div class="mt-6"><Button onclick={() => vault.loadConsents()}>Try again</Button></div>
      {:else if vault.state === "syncOff"}
        <h2 class="figure text-[clamp(1.75rem,3vw,2.5rem)]">Sync is off.</h2>
        <p class="text-ink-2 mt-3">Accounts, usage and profiles come from Sync, end-to-end encrypted. Allow Sync in the Privacy center, then turn it on in the HaryX app on your Mac or PC. Machines and privacy work without it.</p>
        <div class="mt-6"><Button href="#privacy">Open Privacy center</Button></div>
      {:else if vault.state === "decodeFailed"}
        <h2 class="figure text-[clamp(1.75rem,3vw,2.5rem)]">Could not open your data.</h2>
        <p class="text-ink-2 mt-3">The passphrase was right but the synced data did not decrypt. Lock and unlock again to retry.</p>
        <div class="mt-6"><Button onclick={() => syncLock.lock()}>Lock</Button></div>
      {:else}
        <span class="bg-live-wash text-live-text mb-6 grid size-11 place-items-center rounded-2xl" aria-hidden="true"><LockIcon class="size-5" /></span>
        <h2 class="figure text-[clamp(1.75rem,3.4vw,2.75rem)]">Unlock your accounts.</h2>
        <p class="text-ink-2 mt-3 mb-8">Your accounts, usage and profiles are end-to-end encrypted. Enter the sync passphrase you set in the HaryX app to read them here.</p>
        <UnlockForm />
      {/if}
    </div>
  </section>
{/if}
