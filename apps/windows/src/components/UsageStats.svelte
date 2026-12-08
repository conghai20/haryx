<script lang="ts">
  // A token report's totals as macOS ProviderUsageContent shows them: Tokens, Estimated API cost,
  // Replies, Output tokens, and Codex's Cached input and Reasoning when the report has them.
  import { money, shortTokens, type UsageRow } from "../lib/usage";

  let { total }: { total: UsageRow & { cachedInput?: number; reasoning?: number } } = $props();

  let tiles = $derived(
    [
      { label: "Tokens", value: shortTokens(total.tokens) },
      { label: "Estimated API cost", value: money(total.cost) },
      { label: "Replies", value: String(total.replies) },
      { label: "Output tokens", value: shortTokens(total.output) },
      total.cachedInput != null ? { label: "Cached input", value: shortTokens(total.cachedInput) } : null,
      total.reasoning != null ? { label: "Reasoning", value: shortTokens(total.reasoning) } : null,
    ].filter((t) => t != null),
  );
</script>

<div class="stats">
  {#each tiles as t (t.label)}
    <div><strong>{t.value}</strong><span class="caption secondary">{t.label}</span></div>
  {/each}
</div>

<style>
  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 28px;
    margin: 12px 0;
  }
  .stats div {
    display: flex;
    flex-direction: column;
  }
  .stats strong {
    font-size: 20px;
    font-variant-numeric: tabular-nums;
  }
</style>
