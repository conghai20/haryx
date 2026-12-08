<script lang="ts">
  // One haryx setting in plain words, with a control matched to its value: a switch for on/off, a
  // picker for a fixed set, a number or text field otherwise. Saves on change (a field on Enter or
  // when focus leaves). The dotted key is in the tooltip.
  import { config } from "../lib/config.svelte";
  import { blankPrompt, settingText, type ConfigEntry } from "../lib/settings";
  import Icon from "./Icon.svelte";

  let { entry }: { entry: ConfigEntry } = $props();

  let text = $derived(settingText(entry.key));
  let id = $derived(`cfg-${entry.key.replace(/\W/g, "-")}`);
  let current = $derived(entry.value == null ? "" : String(entry.value));
  /** The on/off setting this one needs is off: the control is shown but can't be used. */
  let blocked = $derived(text.needs != null && config.entries?.find((e) => e.key === text.needs)?.value === false);

  function commit(e: Event & { currentTarget: HTMLInputElement }) {
    const v = e.currentTarget.value.trim();
    if (v === current) return;
    void config.set(entry.key, v);
  }
</script>

<div class="setting" title={entry.key}>
  <div class="setting-words">
    <label for={id}>{text.label}</label>
    {#if text.caption}<span class="caption">{text.caption}</span>{/if}
  </div>
  <div class="setting-control">
    <!-- Before the control, so every control keeps the column's trailing edge (as macOS). -->
    {#if entry.isSet}
      <button class="plain" aria-label="Reset {text.label} to default" title="Reset to default" onclick={() => config.unset(entry.key)}>
        <Icon name="undo" size={14} />
      </button>
    {/if}
    {#if text.choices}
      <select {id} value={current} onchange={(e) => config.set(entry.key, e.currentTarget.value)}>
        {#each text.choices as c (c)}<option value={c}>{text.choiceLabels?.[c] ?? c}</option>{/each}
      </select>
    {:else if typeof entry.value === "boolean"}
      <input
        {id}
        type="checkbox"
        role="switch"
        class="switch"
        disabled={blocked}
        checked={entry.value}
        onchange={(e) => config.set(entry.key, e.currentTarget.checked ? "true" : "false")}
      />
    {:else}
      <input
        {id}
        class="field"
        inputmode={text.unit ? "decimal" : "text"}
        value={current}
        placeholder={blankPrompt(entry.key, config.entries ?? [])}
        onchange={commit}
        onkeydown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") e.currentTarget.value = current;
        }}
      />
      <!-- A blank field uses the default: no unit after it. -->
      <span class="unit caption" aria-hidden={!text.unit || current === ""}>{current === "" ? "" : (text.unit ?? "")}</span>
    {/if}
  </div>
</div>

<style>
  .field {
    width: 96px;
    text-align: right;
  }
  .unit {
    min-width: 24px;
  }
  .plain {
    display: inline-flex;
  }
</style>
