<script lang="ts">
  // Codex's auto-switch: on or off, the percent that triggers a switch, and whether API keys may take
  // over once every ChatGPT account is spent (`haryx ai --provider codex auto`).
  import { onMount } from "svelte";
  import { codex } from "../lib/codex.svelte";
  import { store } from "../lib/store.svelte";

  onMount(() => void codex.loadAuto());

  function setThreshold(e: Event & { currentTarget: HTMLInputElement }) {
    const n = Number(e.currentTarget.value);
    if (Number.isFinite(n) && n >= 1 && n <= 100) void codex.setAutoOption({ threshold: n });
    else e.currentTarget.value = String(codex.threshold ?? "");
  }
</script>

<div class="rows">
  <label class="line">
    <span class="words">
      <span>Switch Codex when the account in use runs low</span>
      <span class="caption">To the account with the most left. Checks every 5 minutes, even with HaryX closed.</span>
    </span>
    <input type="checkbox" role="switch" class="switch" checked={codex.autoSwitch} disabled={!!store.busy}
      onchange={(e) => codex.setAutoSwitch(e.currentTarget.checked)} />
  </label>
  <label class="line">
    <span>Switch at</span>
    <span class="value">
      <input type="number" min="1" max="100" step="1" value={codex.threshold ?? ""} placeholder="–" disabled={!!store.busy}
        aria-label="Switch at this percent of the 5-hour or weekly window" onchange={setThreshold} />
      <span class="secondary">% of the 5-hour or weekly window</span>
    </span>
  </label>
  <label class="line">
    <span class="words">
      <span>API keys as overflow</span>
      <span class="caption">Let API keys take over once every ChatGPT account is spent. They are billed per token.</span>
    </span>
    <input type="checkbox" role="switch" class="switch" checked={codex.apiKeysAsOverflow} disabled={!!store.busy}
      onchange={(e) => codex.setAutoOption({ apiKeys: e.currentTarget.checked })} />
  </label>
</div>

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 720px;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .words {
    display: flex;
    flex-direction: column;
  }
  .value {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .value input {
    width: 64px;
    font-variant-numeric: tabular-nums;
  }
</style>
