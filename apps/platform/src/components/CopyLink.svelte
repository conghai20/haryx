<script lang="ts">
  // A link to hand to someone else (a team invite), in a ruled mono field with Copy beside it.
  import { Button } from "$lib/components/ui/button/index.js";
  let { value, label = "Link" }: { value: string; label?: string } = $props();
  let copyState = $state<"idle" | "copied" | "selected">("idle");
  let field = $state<HTMLElement>();

  async function copy() {
    try {
      await navigator.clipboard.writeText(value);
      copyState = "copied";
    } catch {
      if (field) getSelection()?.selectAllChildren(field);
      copyState = "selected";
    }
    setTimeout(() => (copyState = "idle"), 1800);
  }
</script>

<div class="flex max-w-xl items-stretch gap-2">
  <div class="border-rule-strong flex min-w-0 flex-1 items-center overflow-x-auto rounded-[2px] border px-3 py-2.5 font-mono text-[13px]" aria-label={label}>
    <code bind:this={field} class="whitespace-nowrap">{value}</code>
  </div>
  <Button variant={copyState === "copied" ? "outline" : "default"} onclick={copy} aria-live="polite">{copyState === "copied" ? "Copied" : copyState === "selected" ? "Selected" : "Copy link"}</Button>
</div>
