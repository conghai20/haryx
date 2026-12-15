<script lang="ts">
  // The flyout's open row for every provider but Claude (macOS ProviderPanelBody): its compact
  // notices, the lead account (the one in use; Antigravity's, the one a run starts as) with each
  // window as a Usage Bar, the others in Claude's next-in-line columns with Use, Sign In or Run…,
  // then Run and the way into the dashboard. Every figure is % used.
  import * as act from "../lib/accountActions";
  import { feedAtLimit, feedLimitNote } from "../lib/limit";
  import { api } from "../lib/api";
  import { hasUsage, providerName, tightestWindow, type FeedAccount } from "../lib/feed";
  import { SIGN_IN_NEEDED, feedStatus } from "../lib/feedCard";
  import { feed } from "../lib/feed.svelte";
  import { resetLabel } from "../lib/antigravity";
  import { store } from "../lib/store.svelte";
  import { HIGH_PCT, middleEllipsis, pctLabel } from "../lib/tide";
  import Icon from "./Icon.svelte";
  import Mascot from "./Mascot.svelte";
  import ProviderNotices from "./ProviderNotices.svelte";
  import UsageBar from "./UsageBar.svelte";

  let { id }: { id: string } = $props();

  /** Middle-cut row names, as Claude's rows. */
  const ROW_NAME_CHARS = 18;
  /** The lead's windows shown as bars; Antigravity has one per model group and window. */
  const LEAD_WINDOWS = 4;

  let name = $derived(providerName(id, feed.feed));
  let accounts = $derived(feed.accounts(id));
  let lead = $derived(feed.inUse(id));
  let others = $derived(accounts.filter((a) => a.id !== lead?.id));
  let error = $derived(feed.provider(id)?.error ?? null);
  let leadSwitch = $derived(lead ? act.switchLabel(lead) : null);
  let leadSignIn = $derived(lead && !lead.signedIn ? act.signInLabel(lead) : null);

  function run(task: Promise<unknown>) {
    task.catch((e) => store.flash(String(e), true));
  }

  /** "In use" (or "Most quota left"), the plan and the kind of sign-in. */
  function leadLine(a: FeedAccount): string {
    const state = a.active ? "In use" : a.provider === "antigravity" ? "Most quota left" : null;
    return [state, a.plan, act.detailOf(a) || null].filter((x) => x != null).join(" · ");
  }
</script>

<section class="provider-body" aria-label="{name} accounts">
  <ProviderNotices {id} compact />

  {#if lead}
    <div class="lead">
      <div class="lead-row">
        <button class="plain who" title="Open its details in the dashboard" onclick={() => run(api.openDashboard("accounts"))}>
          <Mascot seed={act.seedOf(lead)} mood={act.moodOf(lead)} provider={id} size={36} />
          <span class="who-text">
            <strong class="truncate" title={lead.label}>{middleEllipsis(lead.label, 28)}</strong>
            <span class="caption secondary truncate">{leadLine(lead)}</span>
          </span>
        </button>
        {#if leadSignIn}
          <button class="mini sign-in" onclick={() => run(act.signIn(lead!))}>{leadSignIn}</button>
        {:else if leadSwitch}
          <button class="mini primary" disabled={!!store.busy} onclick={() => run(act.switchTo(lead!))}>{leadSwitch}</button>
        {/if}
      </div>
      {#if lead.windows.length === 0 && feedStatus(lead, null)}
        <p class="note" class:warn-text={!lead.signedIn}>{feedStatus(lead, null)?.text}</p>
      {/if}
      {#each lead.windows.slice(0, LEAD_WINDOWS) as w (w.label)}<UsageBar window={w} off={lead.disabled} />{/each}
    </div>
  {:else if accounts.length === 0 && !error}
    <p class="secondary">No accounts yet. Add one with ＋.</p>
  {/if}

  {#if error}
    <p class="caption warn-text error" title={error}><Icon name="warning" size={12} /> {error}</p>
  {/if}

  {#if others.length > 0}
    <div class="hairline"></div>
    <section class="rows" aria-label="Other {name} accounts">
      <div class="grid head caption secondary" aria-hidden="true">
        <span>Others</span><span class="num">Used</span><span class="num">Resets</span><span></span>
      </div>
      {#each others as a (a.id)}
        {@const tight = tightestWindow(a.windows)}
        <div class="grid row-item">
          <span class="identity" title={a.label}>
            <Mascot seed={act.seedOf(a)} mood={act.moodOf(a)} provider={id} size={18} />
            <span class="truncate">{middleEllipsis(a.label, ROW_NAME_CHARS)}</span>
          </span>
          {#if !a.signedIn}
            <span class="num caption warn-text">{SIGN_IN_NEEDED}</span>
          {:else}
            <span class="num" class:warn-text={(tight?.pct ?? 0) >= HIGH_PCT} title={tight ? `${tight.label}: ${pctLabel(tight.pct)} used` : undefined}
              >{tight ? pctLabel(tight.pct) : a.credential === "api_key" ? "Key" : hasUsage(a.provider) ? "–" : ""}</span
            >
          {/if}
          <span class="num secondary">{resetLabel(tight?.resetsAt ?? null) ?? ""}</span>
          <span class="row-actions">
            {#if !a.signedIn && act.offersSignIn(a)}
              <button class="mini" onclick={() => run(act.signIn(a))}>Sign In</button>
            {:else if act.switchLabel(a)}
              <button
                class="mini"
                disabled={!!store.busy || feedAtLimit(a)}
                title={feedAtLimit(a) ? `${a.label}: ${(feedLimitNote(a, store.now) ?? "at limit").toLowerCase()}` : `Make ${a.label} the account a plain ${id} uses`}
                onclick={() => run(act.switchTo(a))}>Use</button
              >
            {:else if act.canRun(a)}
              <button class="mini" disabled={!a.signedIn} title="Open {name} as {a.label} in a terminal, in a folder you pick" onclick={() => run(act.runInFolder(a))}
                >Run…</button
              >
            {/if}
          </span>
        </div>
      {/each}
    </section>
  {/if}

  <footer>
    {#if lead?.signedIn && act.canRun(lead)}
      <button class="primary run" title="Open {name} as {lead.label} in a terminal, in a folder you pick" onclick={() => run(act.runInFolder(lead!))}
        >Run {middleEllipsis(lead.label, 20)}…</button
      >
    {/if}
    <button class:run={!lead?.signedIn} title="Open {name} accounts in the dashboard" onclick={() => run(api.openDashboard("accounts"))}>Manage</button>
  </footer>
</section>

<style>
  .provider-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    flex: 1;
  }
  .lead {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .lead-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0;
    text-align: left;
  }
  .who-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .note {
    margin: 0;
    color: var(--label-2);
  }
  .warn-text {
    color: var(--amber-text);
  }
  .error {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .hairline {
    margin: 2px 0;
  }
  .rows {
    overflow-y: auto;
    max-height: 300px;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 60px 64px;
    column-gap: 10px;
    align-items: center;
    padding: 4px 8px;
  }
  .row-item {
    border-radius: var(--radius-control);
  }
  .row-item:hover {
    background: color-mix(in srgb, var(--fill-strong) 50%, transparent);
  }
  .identity {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .row-actions {
    display: flex;
    justify-content: flex-end;
  }
  .sign-in {
    background: var(--amber);
    color: light-dark(white, #1c1c1c);
  }
  footer {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }
  .run {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 8px;
  }
</style>
