<script lang="ts">
  // The flyout with Codex picked: unlike Google, Codex has real 5-hour and weekly limits, so the
  // active account leads with its bars, reset and forecast, then the other accounts as rows with
  // their tightest window and Switch. Run opens the active account in a terminal; Manage opens the
  // Codex tab.
  import { api } from "../lib/api";
  import { actions } from "../lib/actions";
  import { codexKind, codexLeft, codexName, codexProblem, type CodexAccount } from "../lib/codex";
  import { codex } from "../lib/codex.svelte";
  import { quotaMood } from "../lib/mascot";
  import { middleEllipsis } from "../lib/tide";
  import { store } from "../lib/store.svelte";
  import Mascot from "./Mascot.svelte";
  import CodexReading from "./CodexReading.svelte";

  const ROW_NAME_CHARS = 18;

  let problem = $derived(codexProblem(codex.doctor));
  let active = $derived(codex.active);
  let others = $derived(codex.accounts.filter((a) => !a.active));
  let loaded = $derived(codex.list != null);

  const seed = (a: CodexAccount) => `codex|${a.email ?? a.num}`;
  const mood = (a: CodexAccount) => quotaMood(a.signedIn, codexLeft(a));

  function run(task: Promise<unknown>) {
    task.catch((e) => store.flash(String(e), true));
  }
</script>

<section class="provider-body" aria-label="Codex accounts">
  {#if problem}
    <div class="banner warn" role="status">
      <span>{problem}</span>
      {#if codex.doctor && !codex.doctor.installed}<code>{codex.doctor.install}</code>{/if}
    </div>
  {/if}

  {#if !loaded}
    <p class="caption secondary">Loading Codex accounts…</p>
  {:else if codex.accounts.length === 0}
    <p class="secondary">No Codex accounts yet. Add a ChatGPT sign-in or an API key in the dashboard.</p>
  {/if}

  {#if active}
    <section class="active" aria-label="Active Codex account">
      <div class="row">
        <Mascot seed={seed(active)} mood={mood(active)} provider="codex" size={32} />
        <div class="who">
          <strong class="truncate" title={codexName(active)}>{middleEllipsis(codexName(active), 28)}</strong>
          <span class="caption secondary truncate">{codexKind(active)}</span>
        </div>
      </div>
      {#if !active.signedIn}
        <p class="caption warn-text">Signed out: the saved sign-in was revoked.</p>
      {:else if active.usage}
        <CodexReading account={active} now={store.now} />
      {/if}
    </section>
  {/if}

  {#if codex.warning}
    <p class="caption warn-text" role="status">{codex.warning}</p>
  {/if}

  {#if others.length > 0}
    <div class="hairline"></div>
    <div class="rows" aria-label="Other Codex accounts">
      {#each others as a (a.num)}
        {@const left = codexLeft(a)}
        <div class="grid row-item">
          <span class="identity" title={codexName(a)}>
            <Mascot seed={seed(a)} mood={mood(a)} provider="codex" size={18} />
            <span class="truncate">{middleEllipsis(codexName(a), ROW_NAME_CHARS)}</span>
          </span>
          {#if !a.signedIn}
            <span class="caption warn-text">Signed out</span>
          {:else if left != null}
            <span class="num" class:warn-text={left <= 20}>{left}% left</span>
          {:else}
            <span class="caption secondary truncate">{codexKind(a)}</span>
          {/if}
          <span class="row-actions">
            {#if a.signedIn}
              <button class="mini" disabled={!!store.busy} title="Make {codexName(a)} the account a plain codex uses"
                onclick={() => run(codex.switchTo(a))}>Switch</button
              >
            {:else}
              <button class="mini" disabled={!!store.busy} title="Sign {codexName(a)} in to ChatGPT again"
                onclick={() => run(codex.signIn(a))}>Sign In Again</button
              >
            {/if}
          </span>
        </div>
      {/each}
    </div>
  {/if}

  {#if codex.error}
    <p class="caption warn-text" title={codex.error.detail}>{codex.error.text}</p>
  {/if}

  <footer>
    {#if active?.signedIn}
      <button class="primary run" title="Open Codex as {codexName(active)} in a terminal, in a folder you pick"
        onclick={() => run(codex.runInFolder(active))}>Run {middleEllipsis(codexName(active), 20)}…</button
      >
    {:else if active}
      <button class="primary run" onclick={() => run(codex.signIn(active))}>Sign In {middleEllipsis(codexName(active), 20)}</button>
    {/if}
    <button class:run={!active} title="Open Codex accounts in the dashboard" onclick={() => run(api.openDashboard("accounts"))}
      >{loaded && codex.accounts.length === 0 ? "Add an Account in the Dashboard" : "Manage"}</button
    >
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
  .banner.warn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }
  .active {
    display: flex;
    flex-direction: column;
    gap: 10px;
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
  }
  .rows {
    overflow-y: auto;
    max-height: 260px;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 90px) auto;
    column-gap: 10px;
    align-items: center;
    padding: 5px 8px;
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
  }
  .num {
    text-align: right;
  }
  .warn-text {
    color: var(--amber);
  }
  p {
    margin: 0;
  }
  code {
    user-select: all;
  }
  footer {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }
  .run {
    flex: 1;
    padding: 8px;
  }
</style>
