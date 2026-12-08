<script lang="ts">
  // A section header's auto-switch state (macOS AutoSwitchState), in secondary on or off: "Auto-switch
  // on" beside the live dot, or "Auto-switch off"; Antigravity's says which account a run starts as.
  // Nothing for a provider without one. A click opens Auto-switch.
  import { antigravity } from "../lib/antigravity.svelte";
  import { codex } from "../lib/codex.svelte";
  import { feed } from "../lib/feed.svelte";
  import { openPane } from "../lib/nav";
  import { store } from "../lib/store.svelte";

  let { id }: { id: string } = $props();

  let on = $derived(
    id === "claude"
      ? store.autoRunning
      : id === "codex"
        ? codex.autoSwitch
        : id === "antigravity"
          ? antigravity.autoSwitch
          : (feed.provider(id)?.autoSwitch?.on ?? null),
  );
  let text = $derived(id === "antigravity" ? (on ? "Run: most quota left" : "Run: account you choose") : on ? "Auto-switch on" : "Auto-switch off");
  let help = $derived(id === "antigravity" ? "Which account `haryx ai run` starts Antigravity with." : "Change it in Auto-switch");
</script>

{#if on != null}
  <button class="plain caption auto" title={help} onclick={() => openPane("auto")}>
    {#if on}<span class="dot"></span>{/if}{text}
  </button>
{/if}

<style>
  .auto {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--label-2);
  }
</style>
