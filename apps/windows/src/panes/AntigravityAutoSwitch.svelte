<script lang="ts">
  // Antigravity has no account in use to move: "Run picks most quota" makes a run without an account
  // start as the one with the most quota left (`haryx ai --provider antigravity auto`). Same block
  // as every provider, without a threshold.
  import { antigravity } from "../lib/antigravity.svelte";
  import AutoSwitchRule from "../components/AutoSwitchRule.svelte";
</script>

<AutoSwitchRule
  provider="antigravity"
  on={antigravity.autoSwitch}
  caption="Run picks most quota: a run without an account starts as the signed-in one with the most left."
  ontoggle={(on) => antigravity.setAutoSwitch(on)}
  footer="A session already running keeps its account."
/>
