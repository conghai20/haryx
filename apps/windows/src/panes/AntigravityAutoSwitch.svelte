<script lang="ts">
  // Antigravity has no account in use to move: "Run picks most quota" makes a run without an account
  // start as the one with the most quota left (`haryx ai --provider antigravity auto`).
  import { antigravity } from "../lib/antigravity.svelte";
</script>

<label class="line">
  <span class="words">
    <span>Run picks most quota</span>
    <span class="caption">A run without an account starts as the one with the most quota left.</span>
  </span>
  <input type="checkbox" role="switch" class="switch" checked={antigravity.autoSwitch}
    onchange={(e) => antigravity.setAutoSwitch(e.currentTarget.checked)} />
</label>

<style>
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    max-width: 720px;
  }
  .words {
    display: flex;
    flex-direction: column;
  }
</style>
