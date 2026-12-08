<script lang="ts">
  // A settings row (DESIGN.md "Settings Row"): name and one-line description on the left, the
  // control (a picker, a field, a stepper or a value) on the right. `for` ties the name to the control.
  import type { Snippet } from "svelte";

  let {
    label,
    caption = null,
    for: forId = undefined,
    indent = false,
    children,
  }: { label: string; caption?: string | null; for?: string; indent?: boolean; children?: Snippet } = $props();
</script>

<div class="setting" class:indent>
  <span class="setting-words">
    {#if forId}<label for={forId}>{label}</label>{:else}<span>{label}</span>{/if}
    {#if caption}<span class="caption">{caption}</span>{/if}
  </span>
  {#if children}<span class="setting-control">{@render children()}</span>{/if}
</div>
