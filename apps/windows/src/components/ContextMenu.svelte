<script lang="ts">
  // A right-click menu at the pointer, drawn from the same sections as a MenuButton: kept inside the
  // window, closed on Escape, a click elsewhere or a pick; arrow keys move between items.
  import { onMount } from "svelte";
  import type { MenuItem, MenuSection } from "./MenuButton.svelte";

  let { sections, x, y, label, onclose }: { sections: MenuSection[]; x: number; y: number; label: string; onclose: () => void } = $props();

  /** Keeps the menu inside the window when opened near an edge. */
  const EDGE_PX = 8;

  let menu: HTMLDivElement;
  let left = $state(0);
  let top = $state(0);

  const items = () => [...menu.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];

  onMount(() => {
    const r = menu.getBoundingClientRect();
    left = Math.max(EDGE_PX, Math.min(x, window.innerWidth - r.width - EDGE_PX));
    top = Math.max(EDGE_PX, Math.min(y, window.innerHeight - r.height - EDGE_PX));
    items()[0]?.focus();
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") return onclose();
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const list = items();
    const i = list.indexOf(document.activeElement as HTMLButtonElement);
    list[(i + (e.key === "ArrowDown" ? 1 : -1) + list.length) % list.length]?.focus();
  }

  function pick(item: MenuItem) {
    onclose();
    void item.onpick();
  }
</script>

<svelte:window {onkeydown} onresize={onclose} />

<!-- The backdrop only catches the click that closes the menu. -->
<div class="backdrop" role="presentation" onclick={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<div bind:this={menu} class="menu" role="menu" aria-label={label} style:left="{left}px" style:top="{top}px">
  {#each sections as section, s (s)}
    {#if s > 0}<div class="sep" role="separator"></div>{/if}
    {#each section.items as item, i (i)}
      <button role="menuitem" class:danger={item.danger} disabled={item.disabled} onclick={() => pick(item)}>{item.label}</button>
    {/each}
  {/each}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
  }
  .menu {
    position: fixed;
    z-index: 21;
    min-width: 200px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    padding: 4px;
    background: var(--surface);
    border-radius: var(--radius-banner);
    box-shadow:
      0 0 0 1px var(--separator),
      0 8px 16px rgb(0 0 0 / 0.14);
  }
  button {
    text-align: left;
    background: transparent;
    padding: 6px 8px;
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--fill);
  }
  .danger {
    color: var(--red-text);
  }
  .sep {
    height: 1px;
    margin: 4px 0;
    background: var(--separator);
  }
</style>
