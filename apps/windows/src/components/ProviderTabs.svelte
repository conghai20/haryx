<script lang="ts" module>
  import type { Provider } from "../lib/gemini";

  export const PROVIDERS = [
    { id: "claude", label: "Claude" },
    { id: "gemini", label: "Gemini" },
    { id: "antigravity", label: "Antigravity" },
  ] as const satisfies readonly { id: Provider; label: string }[];
</script>

<script lang="ts">
  // Whose accounts the dashboard's AI section and the tray flyout show (macOS ProviderTabs): three
  // equal tabs, each with its product's mark. In the 200px nav the mark sits over the name, so
  // "Antigravity" fits; the flyout's `compact` row puts a small mark beside it, so the row stays below
  // the active account in weight. The pick is a neutral raised fill: cyan is for live state.
  import Icon from "./Icon.svelte";

  let {
    provider,
    onpick,
    compact = false,
  }: { provider: Provider; onpick: (p: Provider) => void; compact?: boolean } = $props();
</script>

<div class="provider" class:compact role="group" aria-label="AI provider">
  {#each PROVIDERS as p (p.id)}
    <button
      class="seg"
      class:on={provider === p.id}
      aria-pressed={provider === p.id}
      title="Show {p.label} accounts"
      onclick={() => onpick(p.id)}
      ><Icon name={p.id} size={compact ? 13 : 15} /><span>{p.label}</span></button
    >
  {/each}
</div>

<style>
  .provider {
    display: flex;
    padding: 2px;
    gap: 2px;
    border-radius: 9px;
    background: var(--fill);
  }
  .compact {
    border-radius: 7px;
  }
  .seg {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    padding: 6px 2px;
    border-radius: 7px;
    font-size: 11px;
    font-weight: 500;
    color: var(--label-2);
    background: transparent;
  }
  /* In the 200px nav, equal thirds left "Antigravity" about 6px short: size each tab to its name. */
  .provider:not(.compact) .seg {
    flex: 1 1 auto;
    padding: 6px 4px;
  }
  .seg span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .compact .seg {
    flex-direction: row;
    justify-content: center;
    gap: 6px;
    padding: 3px 2px;
    border-radius: 5px;
    font-size: 12px;
  }
  .seg:hover:not(.on) {
    color: var(--label);
  }
  .seg.on {
    color: var(--label);
    background: var(--fill-strong);
    font-weight: 600;
  }
</style>
