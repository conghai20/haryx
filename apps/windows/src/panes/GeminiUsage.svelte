<script lang="ts">
  // Gemini usage (the AI section with Gemini picked): tokens and an estimated API cost from
  // `haryx ai --provider gemini usage`, grouped by account, model, project or day.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { GEMINI, usageAccountLabel, type GeminiUsage } from "../lib/gemini";
  import { gemini } from "../lib/gemini.svelte";
  import { describeError, type Described } from "../lib/errors";
  import { money, shortTokens } from "../lib/usage";
  import Icon from "../components/Icon.svelte";
  import UsageStats from "../components/UsageStats.svelte";

  const groupings = [
    { id: "account", label: "Account" },
    { id: "model", label: "Model" },
    { id: "project", label: "Project" },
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
  let report = $state<GeminiUsage | null>(null);

  // Bumped on every load; a load that is no longer the latest drops its result.
  let generation = 0;

  async function load() {
    const mine = ++generation;
    loading = true;
    try {
      const r = await api.json<GeminiUsage>([...GEMINI, "usage", "--by", by, "--since", range, "--json"]);
      if (mine !== generation) return;
      report = r;
      error = null;
    } catch (e) {
      if (mine === generation) error = describeError(e, "Couldn't read Gemini usage");
    } finally {
      if (mine === generation) loading = false;
    }
  }

  /** An account row's key is its number: show its name from the account list. */
  function label(key: string | null): string {
    if (key == null || key === "unknown") return "Unknown";
    return by === "account" ? usageAccountLabel(key, gemini.accounts) : key;
  }

  $effect(() => {
    void by;
    void range;
    void load();
  });

  // Account rows are named from the account list; read it once if this pane opened first.
  onMount(() => {
    if (!gemini.list) void gemini.load();
  });

</script>

<p class="secondary description">Tokens and an estimated cost at Google's API prices, from Gemini CLI's sessions.</p>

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
  <button class="plain icon-btn" aria-label="Refresh Gemini usage" title="Read new session lines and refresh" onclick={load}>
    <Icon name="refresh" spinning={loading} />
  </button>
</div>

{#if error}
  <div class="banner error" role="alert" title={error.detail}>
    <span>{error.text}</span>
    <button class="mini" onclick={load}>Try again</button>
  </div>
{:else if loading && !report}
  <p class="secondary" role="status">Reading your Gemini usage…</p>
{/if}

{#if report}
  {#if report.rows.length === 0}
    <p class="secondary">No Gemini usage in this range.</p>
  {:else}
    <UsageStats total={report.total} />
    <table>
      <thead>
        <tr class="caption tertiary">
          <th>{groupings.find((g) => g.id === by)?.label}</th>
          <th class="num">Tokens</th>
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
            <td class="num narrow">{r.replies}</td>
            <td class="num cost" title={r.cost == null ? "Not in the price table" : undefined}>{money(r.cost)}</td>
            <td class="num narrow secondary">{r.share}%</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <p class="caption tertiary">
    Estimated API cost is what the tokens would cost at Google's Gemini API prices as of {report.pricesAsOf}. Models
    missing from the price table show Unknown price. Read from Gemini CLI's session files on this PC each time; HaryX keeps no copy.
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
  .description {
    margin: 0 0 12px;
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
