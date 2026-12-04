<script lang="ts">
  // Antigravity usage (the AI section with Antigravity picked): quota left per account and window,
  // from `haryx ai --provider antigravity usage`. Shares the Accounts pane's store, so it reads
  // Google again only when nothing has been read yet or on Refresh.
  import { onMount } from "svelte";
  import { antigravityName, percentLeft, resetLabel, windowLabel } from "../lib/antigravity";
  import { antigravity } from "../lib/antigravity.svelte";
  import Icon from "../components/Icon.svelte";

  let busy = $derived(antigravity.loading || antigravity.usageLoading);

  onMount(() => {
    if (!antigravity.usage && !busy) void antigravity.refresh();
  });
</script>

<div class="row controls">
  <span class="spacer"></span>
  {#if busy}<span class="caption secondary" role="status">Reading quota…</span>{/if}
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

{#if antigravity.accounts && antigravity.accounts.length === 0}
  <p class="secondary">No Antigravity accounts yet. Add one under Accounts.</p>
{:else if antigravity.accounts}
  <table>
    <thead>
      <tr class="caption tertiary">
        <th>Account</th>
        <th>Models</th>
        <th class="narrow">Window</th>
        <th class="num narrow">Left</th>
        <th class="num reset">Resets</th>
      </tr>
    </thead>
    <tbody>
      {#each antigravity.accounts as a (a.num)}
        {@const usage = antigravity.usage?.get(a.num)}
        {#if usage?.quota?.length}
          {#each usage.quota as q, i (i)}
            <tr>
              <td class="truncate" title={a.email ?? ""}>{i === 0 ? antigravityName(a) : ""}</td>
              <td class="truncate" title={q.group}>{q.group}</td>
              <td class="narrow">{windowLabel(q.window)}</td>
              <td class="num narrow">{percentLeft(q)}%</td>
              <td class="num reset secondary" title={q.resetTime ?? undefined}>{resetLabel(q.resetTime) ?? "—"}</td>
            </tr>
          {/each}
        {:else}
          <tr>
            <td class="truncate" title={a.email ?? ""}>{antigravityName(a)}</td>
            <td colspan="4" class="secondary">
              {#if usage?.error}{usage.error}{:else if antigravity.usageLoading}Reading…{:else}No quota reported{/if}
            </td>
          </tr>
        {/if}
      {/each}
    </tbody>
  </table>
  <p class="caption tertiary">Antigravity is billed by plan; it reports quota left, not tokens.</p>
{:else if busy}
  <p class="secondary" role="status">Reading your Antigravity accounts…</p>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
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
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    margin-top: 12px;
  }
  th {
    text-align: left;
    font-weight: 400;
    padding: 4px 8px;
  }
  td {
    padding: 4px 8px;
    border-top: 1px solid var(--separator);
  }
  .narrow {
    width: 72px;
  }
  .num {
    text-align: right;
  }
  .reset {
    width: 110px;
  }
</style>
