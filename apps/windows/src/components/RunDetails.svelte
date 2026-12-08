<script lang="ts">
  // A run's output behind a "Show details" disclosure. The window shows it only once there is
  // output or the run failed; a failure opens it. The newest output stays in view.
  import { tick } from "svelte";

  let {
    text,
    label,
    open = $bindable(false),
  }: { text: string; label: string; open?: boolean } = $props();

  const uid = `details-${Math.random().toString(36).slice(2)}`;
  let outputEl = $state<HTMLPreElement | null>(null);

  $effect(() => {
    void text;
    if (open) tick().then(() => outputEl?.scrollTo({ top: outputEl.scrollHeight }));
  });
</script>

<div class="details" class:open>
  <button type="button" class="toggle" aria-expanded={open} aria-controls={uid} onclick={() => (open = !open)}>
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
    {open ? "Hide details" : "Show details"}
  </button>
  {#if open}
    <pre id={uid} bind:this={outputEl} aria-label={label}>{text}</pre>
  {/if}
</div>

<style>
  .details {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: none;
  }

  /* Open, the log takes the window's spare height but never squeezes below a few lines. */
  .details.open {
    flex: 1 1 auto;
    min-height: 96px;
  }

  .toggle {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 0;
    padding: 2px 4px;
    margin-left: -4px;
    border: none;
    background: transparent;
    color: var(--label-2);
    font: inherit;
    font-size: 12px;
  }

  .toggle:hover {
    background: var(--fill);
    color: var(--label);
  }

  .toggle svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 120ms ease-out;
  }

  .open .toggle svg {
    transform: rotate(90deg);
  }

  pre {
    flex: 1;
    min-height: 80px;
    max-height: 100%;
    margin: 0;
    padding: 8px;
    overflow: auto;
    border-radius: var(--radius-control);
    background: var(--fill);
    font: 11px/1.4 var(--font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  @media (forced-colors: active) {
    .toggle {
      margin-left: 0;
      padding: 2px 8px;
      border: 1px solid ButtonText;
      color: ButtonText;
    }
    pre {
      border: 1px solid CanvasText;
    }
  }
</style>
