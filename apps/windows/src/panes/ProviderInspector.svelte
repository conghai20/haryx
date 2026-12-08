<script lang="ts">
  // Any non-Claude account in detail, as Claude's inspector lays it out: mascot with its provider
  // badge, name, plan and credential line, each window as a Usage Bar, then the actions the provider
  // supports (Switch, Rename, Sign In Again, Remove), then its extras: Codex's recent sessions on this
  // account and an API key's hint, Gemini's key hint or Vertex project, Antigravity's every model
  // window (already among the bars).
  import * as act from "../lib/accountActions";
  import { resetLabel } from "../lib/antigravity";
  import { tideWindow, windowSeconds, type FeedAccount } from "../lib/feed";
  import { feed } from "../lib/feed.svelte";
  import { store } from "../lib/store.svelte";
  import { SEVEN_DAY_S, pctLabel } from "../lib/tide";
  import { codex } from "../lib/codex.svelte";
  import CodexDialog from "../components/CodexDialog.svelte";
  import CodexSessions from "../components/CodexSessions.svelte";
  import MascotFields from "../components/MascotFields.svelte";
  import Icon from "../components/Icon.svelte";
  import Mascot from "../components/Mascot.svelte";
  import TideStaff from "../components/TideStaff.svelte";

  let { account: a, onclose }: { account: FeedAccount; onclose: () => void } = $props();

  let renaming = $state(false);
  let handingOff = $state(false);
  let showAdvanced = $state(false);
  let mascotKey = $derived(act.seedOf(a));
  let codexAccount = $derived(a.provider === "codex" ? (codex.accounts.find((x) => x.num === a.num) ?? null) : null);
  let draft = $state("");
  let vertex = $derived.by(() => {
    const v = (a.extras as { vertex?: { project?: unknown; location?: unknown } } | null)?.vertex;
    return v && typeof v.project === "string" ? { project: v.project, location: String(v.location ?? "") } : null;
  });
  let switchLabel = $derived(act.switchLabel(a));
  let signIn = $derived(act.signInLabel(a));
  let status = $derived(
    a.active ? { text: "In use", cls: "live" } : !a.signedIn ? { text: "Signed out", cls: "warn" } : { text: "Ready", cls: "" },
  );

  function startRename() {
    draft = a.alias ?? "";
    renaming = true;
  }

  async function saveRename(e: SubmitEvent) {
    e.preventDefault();
    if (await act.rename(a, draft)) renaming = false;
  }

  const run = (task: Promise<unknown>) => void task.catch((e) => store.fail(e, "That didn't work"));

  function onWindowKey(e: KeyboardEvent) {
    if (e.key === "Escape" && !renaming) onclose();
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<aside aria-label="Account details">
  <header>
    <Mascot seed={act.seedOf(a)} mood={act.moodOf(a)} provider={a.provider} size={56} />
    <div class="who">
      {#if renaming}
        <form class="rename" onsubmit={saveRename}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value={draft} aria-label="Name for account {a.num}" placeholder="No name" autofocus onkeydown={(e) => e.key === "Escape" && (renaming = false)} />
          <button type="submit" class="mini primary" disabled={!!store.busy}>Save</button>
          <button type="button" class="mini" onclick={() => (renaming = false)}>Cancel</button>
        </form>
      {:else}
        <strong class="name truncate" title={a.label}>{a.label}</strong>
      {/if}
      <span class="secondary truncate">{feed.provider(a.provider)?.name ?? a.provider}{a.plan ? ` · ${a.plan}` : ""}</span>
      <span class="caption tertiary truncate" title={act.detailOf(a)}>#{a.num}{act.detailOf(a) ? ` · ${act.detailOf(a)}` : ""}</span>
      <span class="state {status.cls}">{status.text}</span>
    </div>
    <button class="plain icon-btn" aria-label="Close details" title="Close (Esc)" onclick={onclose}><Icon name="close" size={14} /></button>
  </header>

  <div class="buttons">
    {#if switchLabel}<button class="primary" disabled={!!store.busy} onclick={() => run(act.switchTo(a))}>{switchLabel}</button>{/if}
    {#if signIn && (!a.signedIn || a.provider === "codex")}
      <button class:prominent={!a.signedIn} onclick={() => run(act.signIn(a))}>{signIn}</button>
    {/if}
    {#if act.canRun(a)}<button onclick={() => run(act.runInFolder(a))}>Run in Terminal…</button>{/if}
    {#if codexAccount && a.signedIn}
      <button disabled={!!store.busy} onclick={() => (handingOff = true)}>Continue a Session Here…</button>
    {/if}
    <button disabled={!!store.busy} onclick={startRename}>Rename…</button>
  </div>

  <section aria-labelledby="insp-usage">
    <h3 id="insp-usage">Usage</h3>
    {#if a.usageError}<p class="note">{a.usageError}</p>{/if}
    {#if a.windows.length === 0}
      <p class="caption secondary">
        {a.credential === "api_key" ? "API keys have no 5-hour or weekly limits." : a.signedIn ? "No reading yet." : "Sign in again to read its limits."}
      </p>
    {/if}
    {#each a.windows as w (w.label)}
      <div class="bar">
        <div class="bar-label caption">
          <span class="secondary">{w.label}</span>
          {#if resetLabel(w.resetsAt)}<span class="tertiary">resets {resetLabel(w.resetsAt)}</span>{/if}
        </div>
        <div class="bar-row">
          <TideStaff window={tideWindow(w)} windowS={windowSeconds(w.kind) ?? SEVEN_DAY_S} now={store.now} height={5} label="{w.label} usage" off={a.disabled} />
          <span class="pct">{pctLabel(w.pct)}</span>
        </div>
      </div>
    {/each}
  </section>

  {#if a.keyHint || vertex}
    <section aria-labelledby="insp-key">
      <h3 id="insp-key">{vertex ? "Vertex AI" : "API key"}</h3>
      {#if vertex}<p class="row"><span>Project</span><span class="secondary">{vertex.project}</span></p>
        <p class="row"><span>Location</span><span class="secondary">{vertex.location}</span></p>{/if}
      {#if a.keyHint}<p class="row"><span>Key</span><span class="secondary">…{a.keyHint}</span></p>{/if}
    </section>
  {/if}

  {#if a.provider === "codex"}
    <section aria-labelledby="insp-sessions">
      <h3 id="insp-sessions">Recent sessions</h3>
      <CodexSessions account={a.num} />
    </section>
  {/if}

  <div class="hairline"></div>
  <div class="actions">
    <button class="danger" disabled={!!store.busy} onclick={() => run(act.remove(a))}>Remove account…</button>
  </div>
  <details bind:open={showAdvanced}>
    <summary>Advanced</summary>
    <div class="advanced">
      <MascotFields style={store.styleByKey(mascotKey)} onsave={(st) => store.setStyleByKey(mascotKey, st)} />
    </div>
  </details>
</aside>

{#if handingOff && codexAccount}
  <CodexDialog kind="handoff" account={codexAccount} onclose={() => (handingOff = false)} />
{/if}

<style>
  aside {
    --badge-ring: var(--surface-card);
    padding: 14px;
    border-radius: var(--radius-card);
    background: var(--fill);
    align-self: start;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  header .plain {
    align-self: flex-start;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: 16px;
    font-weight: 600;
  }
  .state {
    font-weight: 500;
    color: var(--label-2);
  }
  .state.live {
    color: var(--cyan-text);
  }
  .state.warn {
    color: var(--amber);
  }
  .rename {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .rename input {
    flex: 1;
    min-width: 0;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--separator);
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--label-2);
  }
  .bar-label {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-weight: 500;
  }
  .bar-row {
    display: grid;
    grid-template-columns: 1fr 40px;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }
  .pct {
    text-align: right;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  p {
    margin: 0;
  }
  .note {
    color: var(--amber);
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .buttons,
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .prominent {
    background: var(--amber);
    color: light-dark(white, #1c1c1c);
  }
  .danger {
    color: var(--red);
  }
  .icon-btn {
    display: inline-flex;
  }
  details {
    padding-top: 12px;
    border-top: 1px solid var(--separator);
  }
  summary {
    cursor: default;
    font-size: 12px;
    font-weight: 600;
    color: var(--label-2);
  }
  .advanced {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 10px;
  }
</style>
