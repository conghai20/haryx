<script lang="ts">
  // "Advanced": less-used settings folded under a row, closed by default and remembered per page
  // (on this PC) under `storageKey`.
  import type { Snippet } from "svelte";
  import { readKey, writeKey } from "../lib/feed";
  import Icon from "./Icon.svelte";

  let { label = "Advanced", storageKey, children }: { label?: string; storageKey: string; children: Snippet } = $props();

  const id = `disclosure-${Math.random().toString(36).slice(2, 8)}`;
  // svelte-ignore state_referenced_locally
  let open = $state(readKey(storageKey) === "1");

  function toggle() {
    open = !open;
    writeKey(storageKey, open ? "1" : "0");
  }
</script>

<div class="disclosure">
  <button class="plain head" aria-expanded={open} aria-controls={id} onclick={toggle}>
    <span class="chev" class:open><Icon name="chevronRight" size={12} /></span>
    {label}
  </button>
  {#if open}<div {id} class="body">{@render children()}</div>{/if}
</div>

<style>
  .disclosure {
    border-top: 1px solid var(--separator);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-height: 40px;
    padding: 8px 0;
    text-align: left;
    font-weight: 600;
    border-radius: 0;
  }
  .head:hover:not(:disabled) {
    background: transparent;
    color: var(--label);
  }
  .chev {
    display: inline-flex;
    color: var(--label-2);
    transition: transform 120ms ease-out;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .body :global(.setting) {
    padding-left: 18px;
  }
  @media (prefers-reduced-motion: reduce) {
    .chev {
      transition: none;
    }
  }
  @media (forced-colors: active) {
    .disclosure {
      border-top-color: CanvasText;
    }
    .head {
      border: none;
    }
  }
</style>
