<script lang="ts">
  // An on/off setting as a settings row (DESIGN.md "Settings Row"): its name and a one-line
  // description on the left, the app's switch on the right. The whole row is the label.
  let {
    label,
    caption = null,
    checked,
    disabled = false,
    indeterminate = false,
    indent = false,
    title = undefined,
    onchange,
  }: {
    label: string;
    caption?: string | null;
    checked: boolean;
    disabled?: boolean;
    indeterminate?: boolean;
    indent?: boolean;
    /** A tooltip for the caption, when it is a shortened list. */
    title?: string;
    onchange: (on: boolean) => void;
  } = $props();
</script>

<label class="setting" class:indent>
  <span class="setting-words">
    <span>{label}</span>
    {#if caption}<span class="caption" {title}>{caption}</span>{/if}
  </span>
  <span class="setting-control">
    <input
      type="checkbox"
      role="switch"
      class="switch"
      {checked}
      {indeterminate}
      {disabled}
      aria-checked={indeterminate ? "mixed" : checked}
      onchange={(e) => onchange(e.currentTarget.checked)}
    />
  </span>
</label>
