<script lang="ts" module>
  import { antigravity } from "../lib/antigravity.svelte";
  import { gemini } from "../lib/gemini.svelte";
  import { codex } from "../lib/codex.svelte";
  import type { Provider } from "../lib/gemini";

  /** What the flyout shows for `p`: on open and on a tab change. Claude's comes from the main store. */
  export function loadProvider(p: Provider): Promise<unknown> {
    if (p === "google") return Promise.all([antigravity.refresh(), gemini.load(), gemini.checkDoctor()]);
    if (p === "codex") return Promise.all([codex.load(), codex.checkDoctor(), codex.loadAuto()]);
    return Promise.resolve();
  }
</script>

<script lang="ts">
  // The flyout with Google picked (macOS ProviderPanelBody): the Google sign-ins as equal cards, since
  // agy has no active account and none leads; a card opens on click to its quota and Run. Then the API keys and Vertex projects, which run in Gemini CLI (Antigravity CLI signs in
  // with Google only), then Run and Manage. Switching and the tide stay Claude's.
  import { actions } from "../lib/actions";
  import { api } from "../lib/api";
  import { percentLeft, quotaTier, resetLabel, tightest, type AntigravityAccount } from "../lib/antigravity";
  import { doctorProblem, geminiKind, geminiName, type GeminiAccount } from "../lib/gemini";
  import { quotaMood } from "../lib/mascot";
  import { middleEllipsis } from "../lib/tide";
  import { store } from "../lib/store.svelte";
  import Mascot from "./Mascot.svelte";
  import QuotaReading from "./QuotaReading.svelte";


  /** Middle-cut row names, as Claude's rows. */
  const ROW_NAME_CHARS = 18;

  let agyProblem = $derived(antigravity.problem);
  let geminiProblem = $derived(gemini.doctor && doctorProblem(gemini.doctor, "Gemini CLI"));
  let errors = $derived([antigravity.error, gemini.error].filter((e) => e != null));
  /** False while the first lists are read. */
  let loaded = $derived(antigravity.accounts != null && gemini.list != null);
  let signIns = $derived(antigravity.accounts ?? []);
  let keys = $derived(gemini.accounts);

  let agyLead = $derived(antigravity.lead);
  /** The sign-in card open to its quota by model; one at a time. */
  let expanded = $state<number | null>(null);
  let geminiLead = $derived(keys.find((a) => a.active) ?? keys[0] ?? null);
  /** Run's account: the sign-in a run starts as; with no sign-ins, the default key. */
  let leadName = $derived(agyLead ? geminiName(agyLead) : geminiLead ? geminiName(geminiLead) : null);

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
    if (agyLead) run(agyLead.signedIn ? antigravity.runInFolder(agyLead) : antigravity.signIn(agyLead));
    else if (geminiLead) run(gemini.runInFolder(geminiLead));
  }
</script>

{#snippet liveLabel(text: string)}
  <span class="caption live"><span class="dot"></span>{text}</span>
{/snippet}

<section class="provider-body" aria-label="Google accounts">
  {#if agyProblem}
    <div class="banner warn" role="status">
      <span>{agyProblem}</span>
      <button class="mini" onclick={() => run(actions.install("antigravity"))}>Install Antigravity CLI</button>
    </div>
  {/if}

  {#if !loaded}
    <p class="caption secondary">Loading Google accounts…</p>
  {:else if signIns.length === 0 && keys.length === 0}
    <p class="secondary">No Google accounts yet. Add a Google sign-in or an API key in the dashboard.</p>
  {/if}

  {#if signIns.length > 0}
    <section class="sign-ins" aria-label="Google sign-ins">
      <div class="caption secondary section-title">Google sign-ins · Antigravity CLI</div>
      <div class="cards">
        {#each signIns as a (a.num)}
          {@const q = tightest(antigravity.usage?.get(a.num)?.quota)}
          {@const open = expanded === a.num}
          {@const isNext = antigravity.autoSwitch && a === agyLead}
          <div class="card" class:open>
            <button
              class="card-head"
              aria-expanded={open}
              aria-controls="sign-in-{a.num}"
              title={open ? "Hide its quota" : "Show its quota and Run"}
              onclick={() => (expanded = open ? null : a.num)}
            >
              <Mascot seed={agySeed(a)} mood={quotaMood(a.signedIn, agyLeft(a))} size={24} />
              <span class="who">
                <span class="name-line">
                  <strong class="truncate">{middleEllipsis(geminiName(a), ROW_NAME_CHARS)}</strong>
                  {#if isNext}{@render liveLabel("Next run")}{/if}
                </span>
                {#if open && a.email && a.email !== geminiName(a)}<span class="caption secondary truncate">{a.email}</span>{/if}
              </span>
              {#if !a.signedIn}
                <span class="caption warn-text">Signed out</span>
              {:else if q}
                <span class="num" class:warn-text={quotaTier(q) === "warn"} class:limit-text={quotaTier(q) === "limit"}
                  >{percentLeft(q)}%</span
                >
                <span class="num caption secondary">{resetLabel(q.resetTime) ?? ""}</span>
              {:else}
                <span class="num secondary">{antigravity.usageLoading ? "…" : "—"}</span>
              {/if}
              <span class="chevron" aria-hidden="true">›</span>
            </button>
            {#if open}
              <div class="card-body" id="sign-in-{a.num}">
                {#if a.signedIn}
                  <QuotaReading usage={antigravity.usage?.get(a.num)} loading={antigravity.usageLoading} size={22} all />
                {/if}
                <div class="card-actions">
                  {#if a.signedIn}
                    <button class="mini primary" title="Open Antigravity CLI as {geminiName(a)} in a terminal, in a folder you pick"
                      onclick={() => run(antigravity.runInFolder(a))}>Run…</button
                    >
                    <button class="mini" title="Sign in with Google again in Antigravity CLI" onclick={() => run(antigravity.signIn(a))}
                      >Sign In Again</button
                    >
                  {:else}
                    <button class="mini primary" title="Sign in with Google in Antigravity CLI" onclick={() => run(antigravity.signIn(a))}
                      >Sign In</button
                    >
                  {/if}
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>
    </section>
  {/if}

  {#if keys.length > 0}
    {#if geminiProblem}
      <div class="banner warn" role="status">
        <span>{geminiProblem}</span>
        <button class="mini" onclick={() => run(actions.install("gemini"))}>Install Gemini CLI</button>
      </div>
    {/if}
    <div class="hairline"></div>
    <section class="almanac" aria-label="API keys and Vertex projects">
      <div class="grid gemini head caption secondary"><span>API keys · Gemini CLI</span><span>Kind</span><span></span></div>
      <div class="rows">
        {#each keys as a (a.num)}
          <div class="grid gemini row-item">
            <span class="identity" title={geminiName(a)}>
              <Mascot seed={geminiSeed(a)} mood="idle" size={18} />
              <span class="truncate">{middleEllipsis(geminiName(a), ROW_NAME_CHARS)}</span>
            </span>
            <span class="caption secondary truncate" title={geminiKind(a)}
              >{a.active ? `${geminiKind(a)}, default` : geminiKind(a)}</span
            >
            <span class="row-actions">
              {#if !a.active}
                <button class="mini" disabled={!!store.busy} title="Make {geminiName(a)} the account a plain gemini command uses"
                  onclick={() => run(gemini.makeDefault(a))}>Make Default</button
                >
              {/if}
              <button class="mini" title="Open Gemini CLI as {geminiName(a)} in a terminal, in a folder you pick"
                onclick={() => run(gemini.runInFolder(a))}>Run…</button
              >
            </span>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  {#each errors as error (error.text)}
    <p class="caption warn-text" title={error.detail}>{error.text}</p>
  {/each}

  <footer>
    {#if leadName}
      <button
        class="primary run"
        title={agyLead && !agyLead.signedIn
          ? "Sign in with Google in Antigravity CLI"
          : `Open ${agyLead ? "Antigravity" : "Gemini"} CLI as ${leadName} in a terminal, in a folder you pick`}
        onclick={runLead}
        >{agyLead && !agyLead.signedIn ? `Sign In ${leadName}` : `Run ${leadName}…`}</button
      >
    {/if}
    <button class:run={!leadName} title="Open Google accounts in the dashboard" onclick={() => run(api.openDashboard("accounts"))}
      >{loaded && !leadName ? "Add an Account in the Dashboard" : "Manage"}</button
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
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    font-size: 13px;
  }
  .sign-ins {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  .section-title {
    padding: 0 2px;
    font-weight: 500;
  }
  .cards {
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow-y: auto;
    max-height: 340px;
  }
  .card {
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--fill-strong) 35%, transparent);
    transition: background-color 120ms ease-out;
  }
  .card:hover,
  .card.open {
    background: color-mix(in srgb, var(--fill-strong) 65%, transparent);
  }
  .card-head {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 8px 10px;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
    border-radius: inherit;
  }
  .card-head:focus-visible {
    outline-offset: -2px;
  }
  .name-line {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .chevron {
    color: var(--label-3);
    transition: transform 150ms ease-out;
  }
  .card.open .chevron {
    transform: rotate(90deg);
  }
  .card-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 10px 10px;
  }
  .card-actions {
    display: flex;
    gap: 6px;
  }
  @media (prefers-reduced-motion: reduce) {
    .card,
    .chevron {
      transition: none;
    }
  }
  .live {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-weight: 600;
    color: var(--cyan-text);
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
  .grid.gemini {
    grid-template-columns: minmax(0, 1fr) minmax(0, 80px) 146px;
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
