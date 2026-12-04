<script lang="ts">
  // A Google pane section's heading (macOS GoogleSectionTitle): what the accounts are, and which CLI
  // runs them.
  import type { Snippet } from "svelte";

  let { title, detail, children }: { title: string; detail: string; children: Snippet } = $props();
</script>

<section aria-label={title}>
  <h2>{title}</h2>
  <p class="secondary detail">{detail}</p>
  {@render children()}
</section>

<style>
  section {
    margin-bottom: 36px;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }
  .detail {
    margin: 2px 0 12px;
  }
</style>
