<script lang="ts">
  // Shows a section's synced content once the data is open; until then, the shared Gate panel
  // (loading, Sync off, the passphrase form) in its place.
  import type { Snippet } from "svelte";
  import Gate from "./Gate.svelte";
  import { vault } from "../lib/vault.svelte";
  import type { Synced } from "../lib/synced";

  let { children }: { children: Snippet<[Synced]> } = $props();
</script>

{#if vault.state === "ready" && vault.synced}
  {@render children(vault.synced)}
{:else}
  <Gate />
{/if}
