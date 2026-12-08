<script lang="ts">
  // What a synced section shows until its data is open. The hero owns the gate: its headline and its
  // one action (passphrase, Privacy center, Try again, Lock). This side says, in one muted line, why
  // the section is empty and points at the hero, so nothing is said or offered twice.
  import type { Snippet } from "svelte";
  import State from "./State.svelte";
  import { vault } from "../lib/vault.svelte";
  import type { Synced } from "../lib/synced";

  let { what, children }: { what: string; children: Snippet<[Synced]> } = $props();

  // `what` reads mid-sentence: "your usage".
  // The pointer names the hero's action and where it sits (above on phones, left on desktop).
  const gate = $derived.by(() => {
    switch (vault.state) {
      case "error": return { line: `Nothing to show until your settings load.`, act: "Try again" };
      case "syncOff": return { line: `Sync is off, so there's nothing to show here.`, act: "Open the Privacy center" };
      case "decodeFailed": return { line: `Your synced data didn't open.`, act: "Lock and unlock" };
      default: return { line: `Locked. Your sync passphrase opens ${what}.`, act: "Unlock" };
    }
  });
</script>

{#if vault.state === "ready" && vault.synced}
  {@render children(vault.synced)}
{:else if vault.state === "loading" || vault.state === "decoding"}
  <State kind="loading" />
{:else}
  <p class="text-ink-3 border-rule max-w-xl border-t py-6" role="status">
    {gate.line}
    {gate.act} <span class="lg:hidden">above</span><span class="hidden lg:inline">on the left</span>.
  </p>
{/if}
