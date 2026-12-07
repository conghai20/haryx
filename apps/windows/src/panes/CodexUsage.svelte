<script lang="ts">
  // Codex usage (the AI section with Codex picked), laid out as Gemini's: tokens (input, cached
  // input, output, reasoning) and an estimated API cost from `haryx ai --provider codex usage`,
  // grouped by account, model, project, session or day. Codex's plans aren't billed per token, so
  // the cost is always an estimate.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { codexUsageLabel, usageArgs, type CodexUsage } from "../lib/codex";
  import { codex } from "../lib/codex.svelte";
  import { describeError, type Described } from "../lib/errors";
  import { money, shortTokens } from "../lib/usage";
  import Icon from "../components/Icon.svelte";

  const groupings = [
    { id: "account", label: "Account" },
    { id: "model", label: "Model" },
    { id: "project", label: "Project" },
    { id: "session", label: "Session" },
    { id: "day", label: "Day" },
  ];
  const ranges = [
    { id: "7d", label: "7 days" },
    { id: "30d", label: "30 days" },
    { id: "all", label: "All" },
  ];

  let by = $state("account");
  let range = $state("7d");
  let loading = $state(false);
  let error = $state<Described | null>(null);
  let report = $state<CodexUsage | null>(null);

  // Bumped on every load; a load that is no longer the latest drops its result.
  let generation = 0;

  async function load() {
    const mine = ++generation;
    loading = true;
    try {
      const r = await api.json<CodexUsage>(usageArgs(by, range));
      if (mine !== generation) return;
      report = r;
      error = null;
    } catch (e) {
      if (mine === generation) error = describeError(e, "Couldn't read Codex usage");
    } finally {
      if (mine === generation) loading = false;
    }
  }

  /** An account row's key is its number: show its name from the account list. */
  function label(key: string | null): string {
    if (key == null) return "Unknown";
    if (by === "account") return codexUsageLabel(key, codex.accounts);
    return key === "unknown" ? "Unknown" : key;
  }

  $effect(() => {
    void by;
    void range;
    void load();
  });

  // Account rows are named from the account list; read it once if this pane opened first.
  onMount(() => {
    if (!codex.list) void codex.load();
  });

</script>

<div class="row controls">
  <label>Group by
    <select bind:value={by}>
      {#each groupings as g (g.id)}<option value={g.id}>{g.label}</option>{/each}
    </select>
  </label>
  <select aria-label="Range" bind:value={range}>
    {#each ranges as r (r.id)}<option value={r.id}>{r.label}</option>{/each}
  </select>
  <span class="spacer"></span>
  {#if loading}<span class="caption secondary" role="status">Reading…</span>{/if}
  <button class="plain icon-btn" aria-label="Refresh Codex usage" title="Read new session lines and refresh" onclick={load}>
    <Icon name="refresh" spinning={loading} />
  </button>
</div>

{#if error}
  <div class="banner error" role="alert" title={error.detail}>
    <span>{error.text}</span>
    <button class="mini" onclick={load}>Try again</button>
  </div>
{:else if loading && !report}
  <p class="secondary" role="status">Reading your Codex usage…</p>
{/if}

{#if report}
  {#if report.rows.length === 0}
    <p class="secondary">No Codex usage in this range.</p>
  {:else}
    <div class="stats">
      <div><strong>{shortTokens(report.total.tokens)}</strong><span class="caption secondary">Tokens</span></div>
      <div><strong>{money(report.total.cost)}</strong><span class="caption secondary">Estimated API cost</span></div>
      <div><strong>{report.total.replies}</strong><span class="caption secondary">Replies</span></div>
    </div>
    <table>
      <thead>
        <tr class="caption tertiary">
          <th>{groupings.find((g) => g.id === by)?.label}</th>
          <th class="num">Tokens</th>
          <th class="num" title="Input tokens read from the cache">Cached</th>
          <th class="num" title="Output tokens spent reasoning">Reasoning</th>
          <th class="num narrow">Replies</th>
          <th class="num cost">Estimated API cost</th>
          <th class="num narrow">Share</th>
        </tr>
      </thead>
      <tbody>
        {#each report.rows as r (r.key)}
          <tr>
            <td class="truncate" title={r.key ?? ""}>{label(r.key)}</td>
            <td class="num">{shortTokens(r.tokens)}</td>
            <td class="num secondary">{shortTokens(r.cachedInput ?? r.cacheRead)}</td>
            <td class="num secondary">{shortTokens(r.reasoning ?? 0)}</td>
            <td class="num narrow">{r.replies}</td>
            <td class="num cost" title={r.cost == null ? "Not in the price table" : undefined}>{money(r.cost)}</td>
            <td class="num narrow secondary">{r.share}%</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <p class="caption tertiary">
    Estimated API cost is what the tokens would cost at OpenAI's API prices as of {report.pricesAsOf}; ChatGPT plans
    aren't billed per token. Models missing from the price table show —. Read from Codex's session logs on this PC;
    sessions from before HaryX knew the account show as Unknown account.
  </p>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .row label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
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
  .stats {
    display: flex;
    gap: 28px;
    margin: 12px 0;
  }
  .stats div {
    display: flex;
    flex-direction: column;
  }
  .stats strong {
    font-size: 20px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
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
  .num {
    text-align: right;
    width: 90px;
  }
  .num.narrow {
    width: 64px;
  }
  .num.cost {
    width: 140px;
  }
</style>
