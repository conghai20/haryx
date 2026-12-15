<script lang="ts">
  // The Overview's header line: the account used last, its real week, drawn as the tide. It is the
  // same curve as its cyan line in the chart below, stretched across the page.
  import { clock } from "../../lib/clock.svelte";
  import { weekPath, type WeekPoint } from "../../lib/overview";
  import { drawPath } from "../../lib/motion";

  let { points, class: className = "" }: { points: readonly WeekPoint[]; class?: string } = $props();
  const H = 20;
  let width = $state(0);
  const path = $derived(weekPath(points, clock.now, Math.max(width, 1), H));
</script>

<div class="w-full {className}" bind:clientWidth={width}>
  {#if path && width > 0}
    <svg class="block w-full overflow-visible" height={H} viewBox="0 0 {width} {H}" aria-hidden="true">
      {#key width}<path use:drawPath d={path.line} fill="none" class="stroke-live" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round" />{/key}
    </svg>
  {/if}
</div>
