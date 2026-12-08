<script lang="ts">
  // Your own fingerprint, for a member waiting for approval: worked out here from your unlocked
  // sync key (the server's copy is never needed). Locked, it says where else to read it and offers
  // the passphrase form; `formClass` hides that form where the page already shows one.
  import CommandField from "./CommandField.svelte";
  import UnlockForm from "./UnlockForm.svelte";
  import { syncLock } from "../lib/synclock";
  import { fingerprint } from "../lib/teams";

  let { formClass = "" }: { formClass?: string } = $props();

  let value = $state<string | null>(null);
  $effect(() => {
    const key = syncLock.status === "unlocked" ? syncLock.key : null;
    if (!key) { value = null; return; }
    let live = true;
    void fingerprint(key.recipient).then((v) => { if (live) value = v; });
    return () => { live = false; };
  });
</script>

{#if value}
  <div class="grid gap-2">
    <p class="text-ink-2 text-sm">Your fingerprint</p>
    <p class="font-mono text-2xl tracking-wide">{value}</p>
    <p class="text-ink-2 max-w-[40rem]">Read it to the team's admin by a channel you trust, in person or on a call. They approve you when it matches the one HaryX shows them.</p>
  </div>
{:else}
  <div class="grid max-w-xl gap-3">
    <p class="text-ink-2">The admin approves you after you read them your fingerprint. Unlock sync to see it here, or read it in the HaryX app's Team pane or with:</p>
    <CommandField command="haryx team" />
    <div class={formClass}><UnlockForm compact /></div>
  </div>
{/if}
