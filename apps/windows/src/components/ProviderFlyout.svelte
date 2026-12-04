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
  // The flyout with Gemini or Antigravity picked, read like Claude's (macOS ProviderPanelBody): the
  // lead account large (Antigravity: the one with the most quota left, the one a run without an
  // account starts as; Gemini: the default), the others in a table with their own Run, then Run and
  // Manage. Switching and the tide stay Claude's.
  import { actions } from "../lib/actions";
  import { api } from "../lib/api";
  import { percentLeft, quotaTier, resetLabel, tightest, type AntigravityAccount } from "../lib/antigravity";
  import { doctorProblem, geminiKind, geminiName, type GeminiAccount } from "../lib/gemini";
  import { quotaMood } from "../lib/mascot";
  import { middleEllipsis } from "../lib/tide";
  import { store } from "../lib/store.svelte";
  import Mascot from "./Mascot.svelte";
  import QuotaReading from "./QuotaReading.svelte";

  let { provider }: { provider: Exclude<Provider, "claude"> } = $props();

  const LABEL = { gemini: "Gemini", antigravity: "Antigravity" } as const;
  const EMPTY = {
    gemini: "No Gemini accounts yet. Add an API key or a Vertex AI project in the dashboard.",
    antigravity: "No Antigravity accounts yet. Add a Google sign-in in the dashboard.",
  } as const;
  /** Middle-cut row names, as Claude's rows. */
  const ROW_NAME_CHARS = 18;

  let label = $derived(LABEL[provider]);
  let problem = $derived(
    provider === "gemini" ? gemini.doctor && doctorProblem(gemini.doctor, "Gemini CLI") : antigravity.problem,
  );
  let error = $derived(provider === "gemini" ? gemini.error : antigravity.error);
  /** null while the first list is read. */
  let count = $derived(provider === "gemini" ? (gemini.list ? gemini.accounts.length : null) : (antigravity.accounts?.length ?? null));

  let geminiLead = $derived(gemini.accounts.find((a) => a.active) ?? gemini.accounts[0] ?? null);
  let agyLead = $derived(antigravity.lead);
  let leadName = $derived(provider === "gemini" ? (geminiLead ? geminiName(geminiLead) : null) : agyLead ? geminiName(agyLead) : null);

  function agyLeft(a: AntigravityAccount): number | null {
    const q = tightest(antigravity.usage?.get(a.num)?.quota);
    return q ? percentLeft(q) : null;
  }
  const agySeed = (a: AntigravityAccount) => `antigravity|${a.email ?? a.num}`;
  const geminiSeed = (a: GeminiAccount) => `gemini|${a.num}`;

  function run(task: Promise<unknown>) {
    task.catch((e) => store.flash(String(e), true));
  }

  function runLead() {
    if (provider === "gemini" && geminiLead) run(gemini.runInFolder(geminiLead));
    else if (agyLead) run(agyLead.signedIn ? antigravity.runInFolder(agyLead) : antigravity.signIn(agyLead));
  }
</script>

{#snippet liveLabel(text: string)}
  <span class="caption live"><span class="dot"></span>{text}</span>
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
  {:else if provider === "gemini" && geminiLead}
    <section class="lead" aria-label="Default account">
      <div class="row">
        <Mascot seed={geminiSeed(geminiLead)} mood="idle" size={36} />
        <div class="who">
          <strong class="truncate" title={geminiName(geminiLead)}>{geminiName(geminiLead)}</strong>
          <span class="caption meta">
            {#if geminiLead.active}{@render liveLabel("Default")}{/if}
            <span class="truncate">{geminiKind(geminiLead)}</span>
          </span>
        </div>
      </div>
      <p class="caption secondary note">
        {geminiLead.active ? "A plain gemini command uses this account." : "No default yet: a plain gemini command uses its own sign-in."}
      </p>
    </section>
    {@const others = gemini.accounts.filter((a) => a !== geminiLead)}
    {#if others.length > 0}
      <div class="hairline"></div>
      <section class="almanac" aria-label="Other Gemini accounts">
        <div class="grid gemini head caption tertiary"><span>Others</span><span>Kind</span><span></span></div>
        <div class="rows">
          {#each others as a (a.num)}
            <div class="grid gemini row-item">
              <span class="identity" title={geminiName(a)}>
                <Mascot seed={geminiSeed(a)} mood="idle" size={18} />
                <span class="truncate">{middleEllipsis(geminiName(a), ROW_NAME_CHARS)}</span>
              </span>
              <span class="caption tertiary truncate" title={geminiKind(a)}>{geminiKind(a)}</span>
              <span class="row-actions">
                <button class="mini" disabled={!!store.busy} title="Make {geminiName(a)} the account a plain gemini command uses"
                  onclick={() => run(gemini.makeDefault(a))}>Make Default</button
                >
                <button class="mini" title="Open Gemini CLI as {geminiName(a)} in a terminal, in a folder you pick"
                  onclick={() => run(gemini.runInFolder(a))}>Run…</button
                >
              </span>
            </div>
          {/each}
        </div>
      </section>
    {/if}
  {:else if provider === "antigravity" && agyLead}
    <section class="lead" aria-label="Next account">
      <div class="row">
        <Mascot seed={agySeed(agyLead)} mood={quotaMood(agyLead.signedIn, agyLeft(agyLead))} size={36} />
        <div class="who">
          <strong class="truncate" title={geminiName(agyLead)}>{geminiName(agyLead)}</strong>
          <span class="caption meta">
            {#if antigravity.autoSwitch}{@render liveLabel("Next run")}{:else}<span class="secondary">Most quota left</span>{/if}
            {#if agyLead.email}<span class="truncate tertiary" title={agyLead.email}>{agyLead.email}</span>{/if}
          </span>
        </div>
      </div>
      {#if agyLead.signedIn}
        <QuotaReading usage={antigravity.usage?.get(agyLead.num)} loading={antigravity.usageLoading} size={44} />
      {:else}
        <p class="caption warn-text note">Not signed in</p>
      {/if}
    </section>
    {@const others = (antigravity.accounts ?? []).filter((a) => a !== agyLead)}
    {#if others.length > 0}
      <div class="hairline"></div>
      <section class="almanac" aria-label="Other Antigravity accounts">
        <div class="grid agy head caption tertiary"><span>Others</span><span class="num">Left</span><span class="num">Resets</span><span></span></div>
        <div class="rows">
          {#each others as a (a.num)}
            {@const q = tightest(antigravity.usage?.get(a.num)?.quota)}
            <div class="grid agy row-item">
              <span class="identity" title={a.email ?? geminiName(a)}>
                <Mascot seed={agySeed(a)} mood={quotaMood(a.signedIn, agyLeft(a))} size={18} />
                <span class="truncate">{middleEllipsis(geminiName(a), ROW_NAME_CHARS)}</span>
              </span>
              {#if a.signedIn}
                <span class="num" class:warn-text={quotaTier(q) === "warn"} class:limit-text={quotaTier(q) === "limit"}
                  >{q ? `${percentLeft(q)}%` : antigravity.usageLoading ? "…" : "—"}</span
                >
                <span class="num tertiary">{q ? (resetLabel(q.resetTime) ?? "") : ""}</span>
                <button class="mini" title="Open Antigravity CLI as {geminiName(a)} in a terminal, in a folder you pick"
                  onclick={() => run(antigravity.runInFolder(a))}>Run…</button
                >
              {:else}
                <span class="caption warn-text span2">Not signed in</span>
                <button class="mini" title="Sign in with Google in Antigravity CLI, in a terminal" onclick={() => run(antigravity.signIn(a))}
                  >Sign In</button
                >
              {/if}
            </div>
          {/each}
        </div>
      </section>
    {/if}
  {/if}

  {#if error}
    <p class="caption warn-text" title={error.detail}>{error.text}</p>
  {/if}

  <footer>
    {#if leadName}
      <button
        class="primary run"
        title={provider === "antigravity" && agyLead && !agyLead.signedIn
          ? "Sign in with Google in Antigravity CLI, in a terminal"
          : `Open ${label} CLI as ${leadName} in a terminal, in a folder you pick`}
        onclick={runLead}
        >{provider === "antigravity" && agyLead && !agyLead.signedIn ? `Sign In ${leadName}` : `Run ${leadName}…`}</button
      >
    {/if}
    <button class:run={!leadName} title="Open {label} accounts in the dashboard" onclick={() => run(api.openDashboard("accounts"))}
      >{count === 0 ? "Add an Account in the Dashboard" : "Manage"}</button
    >
  </footer>
</section>

<style>
  .provider-body {
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
  }
  .banner.warn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-bottom: 8px;
  }
  .lead {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    font-size: 13px;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .live {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-weight: 600;
    color: var(--cyan-text);
  }
  .note {
    margin: 2px 0 0;
  }
  .warn-text {
    color: var(--amber);
  }
  .limit-text {
    color: var(--red);
  }
  .almanac {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .rows {
    overflow-y: auto;
    max-height: 300px;
  }
  .grid {
    display: grid;
    column-gap: 10px;
    align-items: center;
    padding: 5px 8px;
  }
  .grid.agy {
    grid-template-columns: 1fr 40px 76px 60px;
  }
  .grid.gemini {
    grid-template-columns: minmax(0, 1fr) minmax(0, 80px) 146px;
  }
  .span2 {
    grid-column: span 2;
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
  .row-actions {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
  }
  .grid button {
    white-space: nowrap;
    justify-self: end;
  }
  .num {
    text-align: right;
  }
  p {
    margin: 0;
  }
  footer {
    display: flex;
    gap: 8px;
    margin-top: 12px;
  }
  .run {
    flex: 1;
    padding: 8px;
  }
</style>
