<script lang="ts">
  // Codex's auto-switch, in the shared rule block: on or off, the percent that triggers a switch,
  // and (Advanced) whether API keys may take over once every ChatGPT account is spent
  // (`haryx ai --provider codex auto`).
  import { onMount } from "svelte";
  import { validThreshold } from "../lib/codex";
  import { codex } from "../lib/codex.svelte";
  import { store } from "../lib/store.svelte";
  import { CODEX_RULE } from "../lib/threshold";
  import AutoSwitchRule from "../components/AutoSwitchRule.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";

  onMount(() => void codex.loadAuto());

  function setThreshold(pct: number) {
    // The stepper keeps the range; the CLI takes whole steps of 5.
    const n = Math.round(pct / CODEX_RULE.step) * CODEX_RULE.step;
    if (validThreshold(n)) void codex.setAutoOption({ threshold: n });
  }
</script>

<AutoSwitchRule
  provider="codex"
  on={codex.autoSwitch}
  caption="Moves Codex to the ChatGPT account with the most left when the one in use reaches the line."
  disabled={!!store.busy}
  ontoggle={(on) => codex.setAutoSwitch(on)}
  threshold={codex.threshold ?? null}
  rule={CODEX_RULE}
  onthreshold={setThreshold}
  footer="Checks every 5 minutes, even with HaryX closed."
>
  {#snippet advanced()}
    <SettingSwitch
      label="Include API-key accounts"
      caption="When every ChatGPT account is spent, an API key takes over. Keys bill per token."
      checked={codex.apiKeysAsOverflow}
      disabled={!!store.busy}
      onchange={(on) => codex.setAutoOption({ apiKeys: on })}
    />
  {/snippet}
</AutoSwitchRule>
