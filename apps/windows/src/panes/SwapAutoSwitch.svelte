<script lang="ts">
  // Grok's and Copilot's auto-switch, in the shared rule block: on or off and the percent of the
  // month that triggers a switch (`haryx ai --provider <id> auto`, 50–100%).
  import { feed } from "../lib/feed.svelte";
  import { store } from "../lib/store.svelte";
  import { SWAP_RULE, isSwapProvider } from "../lib/swap";
  import { swap } from "../lib/swap.svelte";
  import AutoSwitchRule from "../components/AutoSwitchRule.svelte";

  let { id }: { id: string } = $props();

  let auto = $derived(feed.provider(id)?.autoSwitch ?? null);
  let name = $derived(feed.provider(id)?.name ?? id);

  function set(change: { on: boolean } | { threshold: number }) {
    if (isSwapProvider(id)) void swap.setAuto(id, change);
  }

  function setThreshold(pct: number) {
    const n = Math.round(pct / SWAP_RULE.step) * SWAP_RULE.step;
    if (n >= SWAP_RULE.min && n <= SWAP_RULE.max) set({ threshold: n });
  }
</script>

<AutoSwitchRule
  provider={id}
  on={auto?.on ?? false}
  caption="Moves {name} to the account with the most left when the one in use reaches the line."
  disabled={!!store.busy}
  ontoggle={(on) => set({ on })}
  threshold={auto?.threshold ?? null}
  rule={SWAP_RULE}
  onthreshold={setThreshold}
  windowCaption="its monthly allowance"
  footer="Checks every 5 minutes, even with HaryX closed."
/>
