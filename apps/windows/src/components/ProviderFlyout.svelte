<script lang="ts" module>
  import { antigravity } from "../lib/antigravity.svelte";
  import { gemini } from "../lib/gemini.svelte";
  import type { Provider } from "../lib/gemini";

  /** What the flyout shows for `p`: on open and on a tab change. Claude's comes from the main store. */
  export function loadProvider(p: Provider): Promise<unknown> {
    if (p === "gemini") return Promise.all([gemini.load(), gemini.checkDoctor()]);
    if (p === "antigravity") return antigravity.refresh();
    return Promise.resolve();
  }
</script>

<script lang="ts">
  // The flyout with Gemini or Antigravity picked (macOS ProviderPanelBody): each account with one
  // Run, and the way into that provider's Accounts pane. Switching, auto-switch and the tide stay Claude's.
  import { actions } from "../lib/actions";
  import { api } from "../lib/api";
  import { percentLeft, quotaLabel, windowLabel, type Quota } from "../lib/antigravity";
  import { doctorProblem, geminiKind, geminiName } from "../lib/gemini";
  import { store } from "../lib/store.svelte";

  let { provider }: { provider: Exclude<Provider, "claude"> } = $props();

  const LABEL = { gemini: "Gemini", antigravity: "Antigravity" } as const;
  const EMPTY = {
    gemini: "No Gemini accounts yet. Add an API key or a Vertex AI project in the dashboard.",
    antigravity: "No Antigravity accounts yet. Add a Google sign-in in the dashboard.",
  } as const;
  /** Below this much left the bar turns amber (the Accounts pane's LOW_QUOTA). */
  const LOW_QUOTA = 20;
  let label = $derived(LABEL[provider]);
  let problem = $derived(
    provider === "gemini"
      ? gemini.doctor && doctorProblem(gemini.doctor, "Gemini CLI")
      : antigravity.problem,
  );
  let error = $derived(provider === "gemini" ? gemini.error : antigravity.error);
  /** null while the first list is read. */
  let count = $derived(provider === "gemini" ? (gemini.list ? gemini.accounts.length : null) : (antigravity.accounts?.length ?? null));

  /** The quota window with least left: the one that stops the account first. */
  function tightest(num: number): Quota | null {
    const quota = antigravity.usage?.get(num)?.quota ?? [];
    return quota.reduce<Quota | null>((min, q) => (!min || q.remainingFraction < min.remainingFraction ? q : min), null);
  }

  function run(task: Promise<unknown>) {
    task.catch((e) => store.flash(String(e), true));
  }
</script>

{#snippet row(name: string, detail: string | null, warn: boolean, actions: import("svelte").Snippet, badge?: string, below?: import("svelte").Snippet)}
  <div class="row-item">
    <div class="line">
      <div class="who">
        <div class="name">
          <span class="truncate" title={name}>{name}</span>
          {#if badge}<span class="badge">{badge}</span>{/if}
        </div>
        {#if detail}<div class="caption truncate" class:warn-text={warn} class:secondary={!warn} title={detail}>{detail}</div>{/if}
      </div>
      <div class="actions">{@render actions()}</div>
    </div>
    {#if below}{@render below()}{/if}
  </div>
{/snippet}

{#snippet quota(num: number)}
  {@const q = tightest(num)}
  {#if q}
    <div class="meter" title="{q.group}, the window with least left">
      <span class="caption secondary">{windowLabel(q.window)}</span>
      <span class="track" aria-hidden="true"><span class="fill" class:low={percentLeft(q) < LOW_QUOTA} style:width="{percentLeft(q)}%"></span></span>
      <span class="caption secondary">{quotaLabel(q)}</span>
    </div>
  {:else if antigravity.usage?.get(num)?.error}
    <div class="caption tertiary truncate">Quota: {antigravity.usage?.get(num)?.error}</div>
  {:else if antigravity.usageLoading}
    <div class="caption tertiary" role="status">Reading quota…</div>
  {/if}
{/snippet}

<section class="provider-body" aria-label="{label} accounts">
  {#if problem}
    <div class="banner warn" role="status">
      <span>{problem}</span>
      <button class="mini" onclick={() => run(actions.terminal({ kind: provider === "gemini" ? "install-gemini" : "install-antigravity" }))}
        >Install {label} CLI</button
      >
    </div>
  {/if}

  {#if count === null}
    <p class="caption secondary">Loading {label} accounts…</p>
  {:else if count === 0}
    <p class="secondary">{EMPTY[provider]}</p>
  {:else}
    <div class="rows">
      {#if provider === "gemini"}
        {#each gemini.accounts as a (a.num)}
          {#snippet geminiActions()}
            {#if !a.active}
              <button class="mini" disabled={!!store.busy} title="Make {geminiName(a)} the account a plain gemini command uses"
                onclick={() => run(gemini.makeDefault(a))}>Make Default</button
              >
            {/if}
            <button class="mini" title="Open Gemini CLI as {geminiName(a)} in a terminal, in a folder you pick"
              onclick={() => run(gemini.runInFolder(a))}>Run…</button
            >
          {/snippet}
          {@render row(geminiName(a), geminiKind(a), false, geminiActions, a.active ? "Default" : undefined)}
        {/each}
      {:else}
        {#each antigravity.accounts ?? [] as a (a.num)}
          {#snippet agyActions()}
            {#if a.signedIn}
              <button class="mini" title="Open Antigravity CLI as {geminiName(a)} in a terminal, in a folder you pick"
                onclick={() => run(antigravity.runInFolder(a))}>Run…</button
              >
            {:else}
              <button class="mini" title="Sign in with Google in Antigravity CLI, in a terminal" onclick={() => run(antigravity.signIn(a))}
                >Sign In</button
              >
            {/if}
          {/snippet}
          {#snippet agyQuota()}{#if a.signedIn}{@render quota(a.num)}{/if}{/snippet}
          {@render row(geminiName(a), a.email ?? (a.signedIn ? null : "Not signed in"), !a.signedIn, agyActions, undefined, agyQuota)}
        {/each}
      {/if}
    </div>
  {/if}

  {#if error}
    <p class="caption warn-text" title={error.detail}>{error.text}</p>
  {/if}

  <button class="manage" onclick={() => run(api.openDashboard("accounts"))}>
    {count === 0 ? "Add an Account in the Dashboard" : `Manage ${label} Accounts`}
  </button>
</section>

<style>
  .provider-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .rows {
    max-height: 300px;
    overflow-y: auto;
  }
  .row-item {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 5px 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .who {
    flex: 1 1 auto;
    min-width: 0;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 500;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .meter {
    display: grid;
    grid-template-columns: auto minmax(60px, 1fr) auto;
    align-items: center;
    gap: 8px;
  }
  .track {
    height: 4px;
    border-radius: 2px;
    background: var(--track);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--label-2);
  }
  .fill.low {
    background: var(--amber);
  }
  .banner.warn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }
  .manage {
    width: 100%;
  }
</style>
