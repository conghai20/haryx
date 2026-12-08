<script lang="ts">
  // AI › Accounts with Codex picked (macOS CodexAccountsPane), laid out as Gemini's: the account a
  // plain `codex` uses on a wide card, the others in a grid. Each card shows the kind (ChatGPT plan or
  // API key), the 5-hour and weekly readings with their resets and forecast, and Switch, Run, Continue
  // a session, Rename and Remove. A signed-out ChatGPT account offers Sign In Again (`add --again N`).
  // Below the cards, recent sessions (CodexSessions) with Continue on Another Account.
  import { onMount } from "svelte";
  import { codexKind, codexLeft, codexName, codexProblem, type CodexAccount } from "../lib/codex";
  import { codex } from "../lib/codex.svelte";
  import { quotaMood } from "../lib/mascot";
  import { store } from "../lib/store.svelte";
  import { middleEllipsis } from "../lib/tide";
  import type { MenuSection } from "../components/MenuButton.svelte";
  import Icon from "../components/Icon.svelte";
  import CodexDialog from "../components/CodexDialog.svelte";
  import CodexReading from "../components/CodexReading.svelte";
  import CodexSessions from "../components/CodexSessions.svelte";
  import MenuButton from "../components/MenuButton.svelte";
  import ProviderCard from "../components/ProviderCard.svelte";

  let dialog = $state<{ kind: "key" | "handoff"; account: CodexAccount | null } | null>(null);
  let renaming = $state<number | null>(null);
  let draft = $state("");

  let problem = $derived(codexProblem(codex.doctor));

  onMount(() => {
    void codex.load();
    void codex.checkDoctor();
    void codex.loadAuto();
    void codex.loadSessions();
    void codex.checkRepair();
  });

  function startRename(a: CodexAccount) {
    renaming = a.num;
    draft = a.alias ?? "";
  }

  async function saveRename(e: SubmitEvent, a: CodexAccount) {
    e.preventDefault();
    if (await codex.rename(a, draft)) renaming = null;
  }

  let lead = $derived(codex.active);
  let others = $derived(codex.accounts.filter((a) => a !== lead));

  function menu(a: CodexAccount): MenuSection[] {
    return [
      {
        heading: null,
        items: [
          ...(a.active ? [] : [{ label: "Switch to This Account", onpick: () => codex.switchTo(a), disabled: !!store.busy }]),
          { label: "Run in Terminal…", onpick: () => codex.runInFolder(a) },
          { label: "Continue a Session Here…", onpick: () => (dialog = { kind: "handoff", account: a }) },
          ...(a.credential === "chatgpt" ? [{ label: "Sign In Again", onpick: () => codex.signIn(a) }] : []),
          { label: "Rename…", onpick: () => startRename(a), disabled: !!store.busy },
        ],
      },
      { heading: null, items: [{ label: "Remove…", onpick: () => codex.remove(a), danger: true, disabled: !!store.busy }] },
    ];
  }

  function tag(a: CodexAccount): { text: string; live: boolean } | null {
    if (a.active) return { text: "In use", live: true };
    if (!a.signedIn) return { text: "Signed out", live: false };
    return null;
  }
</script>

<div class="toolbar">
  <label class="auto" title="Switch Codex to the account with the most left when the active one runs low">
    <input type="checkbox" checked={codex.autoSwitch} disabled={!!store.busy}
      onchange={(e) => codex.setAutoSwitch(e.currentTarget.checked)} />
    Auto-switch
  </label>
  {#if codex.loading}<span class="caption secondary" role="status">Reading…</span>{/if}
  <span class="spacer"></span>
  <button disabled={!!store.busy} title="Sign in to ChatGPT in the browser (codex login, in a terminal)" onclick={() => codex.signIn()}
    >Add ChatGPT Account…</button
  >
  <button disabled={!!store.busy} onclick={() => (dialog = { kind: "key", account: null })}>Add API Key</button>
  <MenuButton
    plain
    ariaLabel="More ways to add a Codex account"
    title="More ways to add an account"
    disabled={!!store.busy}
    sections={[
      {
        heading: null,
        items: [
          { label: "Sign In with a Device Code…", onpick: () => codex.signIn(null, true) },
          { label: "Save Current Sign-In", onpick: () => codex.importCurrent() },
        ],
      },
    ]}
  >
    <Icon name="more" />
  </MenuButton>
  <button
    class="plain icon-btn"
    aria-label="Refresh Codex accounts"
    title="Refresh"
    disabled={codex.loading}
    onclick={() => {
      void codex.load();
      void codex.checkDoctor();
      void codex.loadSessions();
    }}><Icon name="refresh" spinning={codex.loading} /></button
  >
</div>

{#if problem && codex.doctor}
  <div class="banner" role="status">
    <span
      >{problem}
      {#if !codex.doctor.installed}Install it: <code>{codex.doctor.install}</code>{/if}</span
    >
    <button class="mini" onclick={() => codex.checkDoctor()}>Check Again</button>
  </div>
{/if}

{#if codex.error && dialog === null}
  <div class="banner error" role="alert" title={codex.error.detail}>
    <span>{codex.error.text}</span>
    <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={() => (codex.error = null)}>
      <Icon name="close" size={12} />
    </button>
  </div>
{/if}

{#if codex.warning}
  <div class="banner" role="status">
    <span>{codex.warning}</span>
    <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={() => (codex.warning = null)}>
      <Icon name="close" size={12} />
    </button>
  </div>
{/if}

{#if codex.unknown}
  <div class="banner" role="status">
    <span>{codex.unknown}</span>
    <button class="mini primary" disabled={!!store.busy} onclick={() => codex.importCurrent()}>Save as New Account</button>
  </div>
{/if}

{#if !codex.list}
  {#if codex.loading}<p class="secondary" role="status">Reading your Codex accounts…</p>{/if}
{:else if codex.accounts.length === 0}
  <div class="empty">
    <p>No Codex accounts yet</p>
    <p class="caption secondary">Sign in to ChatGPT (Plus, Pro, Business) or add an OpenAI API key.</p>
    <div class="actions">
      <button class="primary" onclick={() => codex.signIn()}>Add ChatGPT Account…</button>
      <button onclick={() => (dialog = { kind: "key", account: null })}>Add API Key</button>
    </div>
  </div>
{:else}
  <div class="cards">
    {#if lead}{@render card(lead, true)}{/if}
    {#each others as a (a.num)}{@render card(a, false)}{/each}
  </div>
  <p class="caption tertiary footer">
    The account in use is the one a plain <code>codex</code>, the VS Code extension and the Codex app sign in as. Codex
    sessions already running stay on their account until restarted.
  </p>
  <CodexSessions />
{/if}

{#snippet card(a: CodexAccount, wide: boolean)}
  <ProviderCard seed="codex|{a.email ?? a.num}" mood={quotaMood(a.signedIn, codexLeft(a))} {wide} tag={tag(a)} menu={menu(a)}>
    {#snippet name()}
      {#if renaming === a.num}
        <form class="rename" onsubmit={(e) => saveRename(e, a)}>
          <!-- svelte-ignore a11y_autofocus -->
          <input
            bind:value={draft}
            aria-label="Alias for account {a.num}"
            placeholder="No alias"
            autofocus
            onkeydown={(e) => e.key === "Escape" && (renaming = null)}
          />
          <button type="submit" class="mini primary" disabled={!!store.busy}>Save</button>
          <button type="button" class="mini" onclick={() => (renaming = null)}>Cancel</button>
        </form>
      {:else}
        <strong class="truncate" title={codexName(a)}>{middleEllipsis(codexName(a), wide ? 40 : 24)}</strong>
      {/if}
    {/snippet}
    {#snippet lines()}
      {#if a.alias && a.email}<span class="caption secondary truncate" title={a.email}>{a.email}</span>{/if}
      <span class="caption tertiary truncate" title={codexKind(a)}>#{a.num} · {codexKind(a)}</span>
    {/snippet}
    {#snippet reading()}
      <CodexReading account={a} now={store.now} />
    {/snippet}
    {#snippet actions()}
      {#if a.credential === "chatgpt" && !a.signedIn}
        <button class="mini primary" title="Sign in to ChatGPT again into this account" onclick={() => codex.signIn(a)}
          >Sign In Again…</button
        >
      {:else if !a.active}
        <button class="mini" disabled={!!store.busy} onclick={() => codex.switchTo(a)}>Switch</button>
      {/if}
      <button class="mini" onclick={() => codex.runInFolder(a)}>Run in Terminal…</button>
    {/snippet}
  </ProviderCard>
{/snippet}

{#if dialog}
  <CodexDialog kind={dialog.kind} account={dialog.account} onclose={() => (dialog = null)} />
{/if}

<style>
  .toolbar button {
    white-space: nowrap;
  }
  .auto {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }
  .spacer {
    flex: 1;
  }
  .icon-btn {
    display: inline-flex;
  }
  .banner {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-bottom: 8px;
  }
  .banner > span {
    flex: 1;
  }
  .dismiss {
    padding: 2px 4px;
  }
  code {
    user-select: all;
    white-space: nowrap;
  }
  .empty {
    padding: 24px;
    border-radius: var(--radius-card);
    background: var(--fill);
  }
  .empty p {
    margin: 0 0 4px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 10px;
  }
  .cards {
    --card-width: 264px;
    display: grid;
    grid-template-columns: repeat(auto-fill, min(var(--card-width), 100%));
    gap: 16px;
    align-content: start;
  }
  .rename {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .rename input {
    min-width: 0;
    flex: 1;
  }
  .footer {
    margin: 12px 0 0;
  }
</style>
