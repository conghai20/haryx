<script lang="ts">
  // The first paint while keycloak-js checks the sign-in. Most checks finish within a second; if this
  // one doesn't, say what is happening instead of a silent mark.
  import { onMount } from "svelte";
  import Mark from "../components/brand/Mark.svelte";

  const SAY_AFTER_MS = 1000;
  let slow = $state(false);
  onMount(() => {
    const t = setTimeout(() => (slow = true), SAY_AFTER_MS);
    return () => clearTimeout(t);
  });
</script>

<div class="grid min-h-dvh place-content-center justify-items-center gap-6" role="status">
  <Mark class="starting h-16 w-auto" />
  <p class="text-ink-2 min-h-6 text-sm">{#if slow}Checking your WeCoAp sign-in…{:else}<span class="sr-only">Starting HaryX</span>{/if}</p>
</div>

<style>
  @media (prefers-reduced-motion: no-preference) {
    :global(.starting) { animation: breathe 1.6s cubic-bezier(0.65, 0, 0.35, 1) infinite; }
  }
  @keyframes breathe { 50% { opacity: 0.45; } }
</style>
