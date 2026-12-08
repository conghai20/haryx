<script lang="ts">
  // Usage, Sessions and Auto-switch: one section per shown provider that has a body here, in provider
  // order, under the same section header as Accounts (no Add menu). `filtered` pages open with the
  // provider filter shared with Accounts.
  import type { Component } from "svelte";
  import { feed } from "../lib/feed.svelte";
  import ProviderFilter from "./ProviderFilter.svelte";
  import ProviderHeader from "./ProviderHeader.svelte";

  let {
    bodies,
    filtered = false,
    collapsible = false,
  }: { bodies: Record<string, Component>; filtered?: boolean; collapsible?: boolean } = $props();

  /** Claude always has a section (its pages work before any account is added), unless hidden. */
  let ids = $derived(
    (feed.shown.includes("claude") || feed.hidden.includes("claude") ? feed.shown : ["claude", ...feed.shown]).filter(
      (id) => bodies[id] && (!filtered || feed.passes(id)),
    ),
  );
</script>

{#if filtered}<ProviderFilter />{/if}
{#each ids as id (id)}
  {@const Body = bodies[id]!}
  <section class="provider" aria-labelledby="provider-{id}">
    {#if ids.length > 1 || id !== "claude"}<ProviderHeader {id} {collapsible} />{/if}
    {#if !(collapsible && feed.collapsed.includes(id))}<Body />{/if}
  </section>
{/each}

<style>
  .provider {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .provider + .provider {
    margin-top: 28px;
  }
</style>
