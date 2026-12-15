<script lang="ts">
  // The HARYX wordmark, set in Albula Pro, the display face.
  // Sized by the parent's font-size: the capitals stand about 1em tall, like the stroke lettering
  // it replaced, so every caller keeps its size.
  let { class: className = "" }: { class?: string } = $props();
</script>

<span class="block leading-none {className}" role="img" aria-label="HaryX">
  <span class="block font-[family-name:var(--font-display)] text-[1.4em] leading-none font-semibold tracking-[0.16em] whitespace-nowrap" aria-hidden="true">HARYX</span>
</span>
