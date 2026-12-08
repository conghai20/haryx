<script lang="ts">
  // A percent with − and + beside it (macOS Stepper), kept inside the rule's range. Typing a value
  // works too; one out of range is pulled back into it.
  import { clampThreshold, figure, rangeText, stepThreshold, type ThresholdRule } from "../lib/threshold";

  let {
    id,
    value,
    rule,
    label,
    disabled = false,
    onchange,
  }: { id: string; value: number | null; rule: ThresholdRule; label: string; disabled?: boolean; onchange: (pct: number) => void } =
    $props();

  function typed(e: Event & { currentTarget: HTMLInputElement }) {
    const n = Number(e.currentTarget.value);
    if (e.currentTarget.value.trim() === "" || Number.isNaN(n)) {
      e.currentTarget.value = value == null ? "" : figure(value);
      return;
    }
    const pct = clampThreshold(rule, n);
    e.currentTarget.value = figure(pct);
    if (pct !== value) onchange(pct);
  }

  const step = (d: 1 | -1) => value != null && onchange(stepThreshold(rule, value, d));
</script>

<span class="stepper">
  <input
    {id}
    type="text"
    inputmode="decimal"
    value={value == null ? "" : figure(value)}
    placeholder="–"
    {disabled}
    aria-label="{label}, {rangeText(rule)}"
    onchange={typed}
  />
  <span class="unit secondary">%</span>
  <span class="buttons">
    <button aria-label="Lower" disabled={disabled || value == null || value <= rule.min} onclick={() => step(-1)}>−</button>
    <button aria-label="Raise" disabled={disabled || value == null || value >= rule.max} onclick={() => step(1)}>+</button>
  </span>
</span>

<style>
  .stepper {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  input {
    width: 52px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .buttons {
    display: inline-flex;
    gap: 2px;
  }
  .buttons button {
    width: 26px;
    padding: 3px 0;
    font-weight: 600;
  }
</style>
