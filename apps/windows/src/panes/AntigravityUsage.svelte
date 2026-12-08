<script lang="ts">
  // Antigravity usage (macOS QuotaSection): per account, its mascot and name, then each model group's
  // windows as Usage Bars in % used, from the feed. Reads Google again only when nothing has been
  // read yet or on Refresh.
  import { onMount } from "svelte";
  import * as act from "../lib/accountActions";
  import { feedStatus, shortLabel } from "../lib/feedCard";
  import type { FeedWindow } from "../lib/feed";
  import { antigravity } from "../lib/antigravity.svelte";
  import { feed } from "../lib/feed.svelte";
  import Icon from "../components/Icon.svelte";
  import Mascot from "../components/Mascot.svelte";
  import UsageBar from "../components/UsageBar.svelte";

  let busy = $derived(antigravity.loading || antigravity.usageLoading || feed.isLoading("antigravity"));
  let accounts = $derived(feed.accounts("antigravity"));

  /** Windows by model group, the groups in name order. */
  function byGroup(windows: FeedWindow[]): [string, FeedWindow[]][] {
    const groups = new Map<string, FeedWindow[]>();
    for (const w of windows) groups.set(w.group ?? "", [...(groups.get(w.group ?? "") ?? []), w]);
    return [...groups].sort(([a], [b]) => a.localeCompare(b));
  }

  onMount(() => {
    if (!antigravity.usage && !busy) void antigravity.refresh();
  });
</script>

<div class="row controls">
  <p class="secondary description">
    Antigravity is billed by plan; it reports quota used per model group, read from Google when this page opens.
  </p>
  <button
    class="plain icon-btn"
    aria-label="Refresh Antigravity quota"
    title="Refresh"
    disabled={busy}
    onclick={() => antigravity.refresh()}><Icon name="refresh" spinning={busy} /></button
  >
</div>

{#if antigravity.error}
  <div class="banner error" role="alert" title={antigravity.error.detail}>
    <span>{antigravity.error.text}</span>
    <button class="mini" disabled={busy} onclick={() => antigravity.refresh()}>Try again</button>
  </div>
{/if}

{#if accounts.length === 0}
  <p class="secondary" role={busy ? "status" : undefined}>{busy ? "Reading your Antigravity accounts…" : "No Google accounts yet. Add one under Accounts."}</p>
{:else}
  <div class="accounts">
    {#each accounts as a (a.id)}
      <section class="account" aria-label={a.label}>
        <header>
          <Mascot seed={act.seedOf(a)} mood={act.moodOf(a)} provider="antigravity" size={18} />
          <strong class="truncate">{a.label}</strong>
          {#if a.email && a.email !== a.label}<span class="secondary truncate">{a.email}</span>{/if}
        </header>
        {#if a.windows.length === 0}
          <p class="secondary">{feedStatus(a, null)?.text ?? "No reading yet"}</p>
        {/if}
        {#each byGroup(a.windows) as [group, windows] (group)}
          {#if group}<p class="caption secondary group">{group}</p>{/if}
          {#each windows as w (w.label)}<UsageBar window={w} label={shortLabel(w)} off={a.disabled} />{/each}
        {/each}
      </section>
    {/each}
  </div>
{/if}

<style>
  .row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .description {
    flex: 1;
    margin: 0;
  }
  .icon-btn {
    display: inline-flex;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
  }
  .banner span {
    flex: 1;
  }
  .accounts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 16px;
    margin-top: 12px;
  }
  .account {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: var(--radius-card);
    background: var(--fill);
    --badge-ring: var(--surface-card);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .group {
    margin: 4px 0 0;
    font-weight: 500;
  }
  p {
    margin: 0;
  }
</style>
