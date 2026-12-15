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
  // Each body gets its provider `id`; the older bodies take no props and ignore it.
  }: { bodies: Record<string, Component<any>>; filtered?: boolean; collapsible?: boolean } = $props();

  /** Claude always has a section unless hidden (`feed.shown`): its pages work before any account. */
  let ids = $derived(feed.shown.filter((id) => bodies[id] && (!filtered || feed.passes(id))));
</script>

{#if filtered}<ProviderFilter />{/if}
{#each ids as id (id)}
  {@const Body = bodies[id]!}
  <section class="provider" aria-labelledby="provider-{id}">
    {#if ids.length > 1 || id !== "claude"}<ProviderHeader {id} {collapsible} />{/if}
    {#if !(collapsible && feed.collapsed.includes(id))}<Body {id} />{/if}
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
