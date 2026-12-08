<script lang="ts">
  // Auto-switch: start or stop the `haryx auto --json` loop, run one check, its rules (the CLI's
  // autoswitch.* settings, here only), and the live log beside them, as macOS's split view.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { config } from "../lib/config.svelte";
  import { ruleEntries } from "../lib/settings";
  import { store } from "../lib/store.svelte";
  import type { AutoEvent, RunResult } from "../lib/types";
  import { foldLog, logClock, logSummary } from "../lib/autoLog";
  import AutoSwitchRule from "../components/AutoSwitchRule.svelte";
  import ConfigRow from "../components/ConfigRow.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";
  import { CLAUDE_RULE, figure } from "../lib/threshold";
  import Icon, { type IconName } from "../components/Icon.svelte";

  let log = $derived([...store.autoLog].reverse());
  let hidePolls = $state(true);
  // Routine checks (polls and no-switch decisions with nothing to act on) fold into one line each run.
  let shown = $derived(hidePolls ? foldLog(log) : log.map((event) => ({ event, count: 1, since: event.ts })));
  let rules = $derived(ruleEntries(config.entries ?? []));
  /** In view under the threshold; every other autoswitch.* key (any new one too) is Advanced. */
  const IN_VIEW = ["autoswitch.strategy"];
  let inView = $derived(rules.filter((e) => IN_VIEW.includes(e.key)));
  let advancedRules = $derived(rules.filter((e) => e.key !== "autoswitch.threshold" && !IN_VIEW.includes(e.key)));
  let threshold = $derived.by(() => {
    const v = rules.find((e) => e.key === "autoswitch.threshold")?.value;
    return typeof v === "number" ? v : 90;
  });
  let lastPoll = $derived([...store.autoLog].reverse().find((e) => e.kind === "poll") ?? null);

  onMount(() => void config.load());

  async function runOnce() {
    store.busy = "Checking";
    try {
      const args = ["auto", "--once", "--json", ...(store.prefs?.autoSwitchDryRun ? ["--dry-run"] : [])];
      const r: RunResult = await api.haryx(args);
      if (r.status === 1) store.fail(r.message, "The check failed");
      else store.flash(r.status === 0 ? "Switched" : r.status === 2 ? "No switch needed" : "No account can take over right now");
    } catch (e) {
      store.fail(e, "The check failed");
    } finally {
      store.busy = null;
    }
  }


  function ago(ts: string | null): string | null {
    if (!ts) return null;
    const minutes = Math.round((store.now - new Date(ts).getTime()) / 60_000);
    if (Number.isNaN(minutes)) return null;
    return minutes < 1 ? "just now" : minutes < 60 ? `${minutes} min ago` : `${Math.floor(minutes / 60)} h ago`;
  }

  const severityIcon: Record<AutoEvent["severity"], IconName> = {
    info: "refresh",
    notable: "switch",
    problem: "warning",
  };
</script>

<div class="split">
  <div class="main">
    {#if config.error}
      <div class="banner error" role="alert" title={config.errorDetail ?? ""}>
        <span>{config.error}</span>
        <button class="mini" onclick={() => config.load()}>Try again</button>
      </div>
    {/if}
    <AutoSwitchRule
      provider="claude"
      on={store.autoRunning}
      caption="Moves Claude to another of your own accounts when the one in use reaches the line."
      ontoggle={(on) => on !== store.autoRunning && store.toggleAuto()}
      threshold={config.entries ? threshold : null}
      rule={CLAUDE_RULE}
      onthreshold={(pct) => config.set("autoswitch.threshold", figure(pct))}
      footer="Runs haryx auto inside HaryX, and every decision appears in the log. Plan limits are set by Anthropic; use only accounts you hold yourself."
    >
      {#snippet status()}
        <p class="status caption" class:live={store.autoRunning} role="status">
          <Icon name="autoSwitch" size={14} />
          {store.autoRunning ? "Running" : "Off"}{#if ago(lastPoll?.ts ?? null)}<span class="secondary"> · last check {ago(lastPoll?.ts ?? null)}</span>{/if}
        </p>
      {/snippet}
      {#snippet extra()}
        {#if !config.entries && !config.error}<p class="secondary settings-note" role="status">Reading the rules…</p>{/if}
        {#each inView as entry (entry.key)}<ConfigRow {entry} />{/each}
        <SettingSwitch
          label="Always start when HaryX starts"
          caption="Off: it comes back after a quit only if it was running."
          checked={store.prefs?.autoSwitchOnLaunch ?? false}
          onchange={(on) => store.savePrefs({ autoSwitchOnLaunch: on })}
        />
        <div class="setting-actions"><button disabled={!!store.busy} onclick={runOnce}>Check once now</button></div>
      {/snippet}
      {#snippet advanced()}
        {#each advancedRules as entry (entry.key)}<ConfigRow {entry} />{/each}
        <SettingSwitch
          label="Dry run"
          caption="Log the decisions without switching."
          disabled={store.autoRunning}
          checked={store.prefs?.autoSwitchDryRun ?? false}
          onchange={(on) => store.savePrefs({ autoSwitchDryRun: on })}
        />
      {/snippet}
    </AutoSwitchRule>
  </div>

  <aside class="log-pane" aria-labelledby="log-title">
    <div class="log-head">
      <h2 id="log-title">Log</h2>
      <label class="check caption">Hide routine checks <input type="checkbox" role="switch" class="switch" bind:checked={hidePolls} /></label>
    </div>
    {#if shown.length === 0}
      <p class="secondary empty">No events yet.</p>
    {:else}
      <ol class="log">
        {#each shown as line, i (`${line.event.ts ?? ""}-${line.event.kind}-${i}`)}
          <li class={line.event.severity}>
            <span class="ev-icon"><Icon name={severityIcon[line.event.severity] ?? "refresh"} size={14} /></span>
            <span class="ev-text">
              <span>{logSummary(line, logClock)}</span>
              <span class="caption secondary">{logClock(line.event.ts)}</span>
            </span>
          </li>
        {/each}
      </ol>
    {/if}
  </aside>
</div>

<style>
  .split {
    display: grid;
    grid-template-columns: minmax(360px, 640px) minmax(260px, 1fr);
    gap: 24px;
    align-items: start;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 0 0 8px;
    color: var(--label-2);
  }
  .status.live {
    color: var(--cyan-text);
  }
  .log-head h2 {
    font-size: 13px;
    font-weight: 600;
    margin: 0 0 4px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .banner span {
    flex: 1;
  }
  .log-pane {
    position: sticky;
    top: 0;
    padding-left: 20px;
    border-left: 1px solid var(--separator);
  }
  .log-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .log {
    list-style: none;
    padding: 0;
    margin: 8px 0 0;
  }
  .log li {
    display: flex;
    gap: 8px;
    padding: 6px 0;
    border-top: 1px solid var(--separator);
  }
  .ev-icon {
    color: var(--label-3);
    padding-top: 2px;
  }
  .ev-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .log li.notable .ev-icon {
    color: var(--cyan-text);
  }
  .log li.notable .ev-text > span:first-child {
    font-weight: 600;
  }
  .log li.problem,
  .log li.problem .ev-icon {
    color: var(--red-text);
  }
  .empty {
    margin-top: 24px;
    text-align: center;
  }
  p {
    margin: 0;
  }
  @media (max-width: 900px) {
    .split {
      grid-template-columns: 1fr;
    }
    .log-pane {
      position: static;
      padding-left: 0;
      border-left: none;
    }
  }
</style>
