<script lang="ts">
  // Backup & maintenance: the doctor report (`haryx ai doctor`, shown whether or not anything is
  // wrong), export and import accounts, cswap and usage imports, unclaimed credentials, and (last,
  // on its own) erasing everything. The CLI's version and upgrade live in About & updates.
  // Destructive actions ask first; purge also answers the CLI's own y/N prompt.
  import { onMount } from "svelte";
  import { ask, open, save } from "@tauri-apps/plugin-dialog";
  import { parseUnclaimed, type Unclaimed } from "../lib/account";
  import { actions } from "../lib/actions";
  import { api } from "../lib/api";
  import { describeError } from "../lib/errors";
  import { providerName } from "../lib/feed";
  import { store } from "../lib/store.svelte";
  import { middleTruncate } from "../lib/text";
  import { displayName } from "../lib/tide";
  import Icon from "../components/Icon.svelte";
  import Setting from "../components/Setting.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";

  const JSON_FILTER = [{ name: "JSON", extensions: ["json"] }];
  /** How long imported usage readings stand in before this PC reads usage itself (as macOS). */
  const HOLD_CHOICES: { seconds: number; label: string }[] = [
    { seconds: 0, label: "Don't (read usage again now)" },
    { seconds: 300, label: "5 minutes" },
    { seconds: 900, label: "15 minutes" },
    { seconds: 3600, label: "1 hour" },
    { seconds: 86_400, label: "24 hours" },
  ];
  /** Export rows: long emails are cut in the middle so shared starts stay apart. */
  const NAME_MAX = 44;
  const PURGE_WORD = "PURGE";

  /** Accounts ticked for export; all of them to start with. */
  let exportSlots = $state<number[] | null>(null);
  let chosen = $derived(exportSlots ?? store.accounts.map((a) => a.number));
  let exportFull = $state(false);
  let showExportAccounts = $state(false);
  // A card's "Export…": tick that account and unfold the list so it shows what is ticked.
  $effect(() => {
    const slots = store.exportSelection;
    if (!slots) return;
    exportSlots = slots;
    showExportAccounts = true;
    store.exportSelection = null;
  });
  let importForce = $state(false);
  let holdSeconds = $state(0);
  let unclaimed = $state<Unclaimed[] | null>(null);
  let unclaimedError = $state<{ text: string; detail: string } | null>(null);
  let purgeText = $state("");
  let checking = $state(false);

  async function runDoctor() {
    checking = true;
    await store.checkClaudeSetup();
    checking = false;
  }

  const today = () => new Date().toISOString().slice(0, 10);
  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

  let unclaimedLoading = $state(false);

  async function loadUnclaimed() {
    unclaimedLoading = true;
    try {
      const r = await api.haryx(["unclaimed", "--json"]);
      if (!r.ok) throw r.message;
      unclaimed = parseUnclaimed(r.stdout);
      unclaimedError = null;
    } catch (e) {
      unclaimedError = describeError(e, "Couldn't read unclaimed credentials");
    } finally {
      unclaimedLoading = false;
    }
  }

  async function exportAccounts() {
    try {
      const path = await save({ defaultPath: `haryx-export-${today()}.json`, filters: JSON_FILTER });
      if (!path) return;
      // Every account ticked: export all, so accounts added later are not left out (as macOS).
      const some = chosen.length < store.accounts.length ? ["--account", chosen.join(",")] : [];
      const args = ["export", path, ...some, ...(exportFull ? ["--full"] : [])];
      await store.run("Exporting", args, { success: `Exported to ${fileName(path)}` });
    } catch (e) {
      store.fail(e, "Couldn't export");
    }
  }

  async function pickJson(): Promise<string | null> {
    const path = await open({ multiple: false, directory: false, filters: JSON_FILTER });
    return typeof path === "string" ? path : null;
  }

  async function importAccounts() {
    try {
      const path = await pickJson();
      if (path) await store.run("Importing", ["import", path, ...(importForce ? ["--force"] : [])]);
    } catch (e) {
      store.fail(e, "Couldn't import");
    }
  }

  async function importUsage() {
    try {
      const path = await pickJson();
      if (!path) return;
      const hold = holdSeconds;
      await store.run("Importing usage", ["import-usage", path, ...(hold > 0 ? ["--hold", String(hold)] : [])]);
    } catch (e) {
      store.fail(e, "Couldn't import usage");
    }
  }

  const importCswap = () =>
    store.run("Importing from cswap", ["import", "--from-cswap"], { success: "Accounts imported from cswap" });

  async function purgeEntry(u: Unclaimed) {
    const ok = await ask(`Delete the stashed credential ${u.id} (account ${u.slot})? Recovery is signing in again.`, {
      title: "Purge credential",
      kind: "warning",
      okLabel: "Purge",
      cancelLabel: "Cancel",
    });
    if (!ok) return;
    await store.run("Purging", ["unclaimed", "--purge", u.id]);
    await loadUnclaimed();
  }

  async function purgeAll() {
    const ok = await ask(
      "Every stored account, backup and setting is removed. Your current Claude Code login stays as it is. This can't be undone.",
      { title: "Purge all account data?", kind: "warning", okLabel: "Purge everything", cancelLabel: "Cancel" },
    );
    purgeText = "";
    if (!ok) return;
    try {
      if (store.autoRunning) await store.toggleAuto();
    } catch (e) {
      store.fail(e, "Couldn't stop auto-switch before erasing");
      return;
    }
    await store.run("Purging all data", ["purge"], { stdin: "y\n", success: "All account data removed" });
    await loadUnclaimed();
  }

  /** The folded account list's one line: all of them, some, or none. */
  let exportSummary = $derived(
    chosen.length === store.accounts.length ? `All ${chosen.length}` : `${chosen.length} of ${store.accounts.length}`,
  );

  function toggleExport(n: number, on: boolean) {
    exportSlots = on ? [...chosen.filter((x) => x !== n), n].sort((a, b) => a - b) : chosen.filter((x) => x !== n);
  }

  onMount(loadUnclaimed);
</script>

<section class="settings-section" aria-labelledby="t-doctor">
  <div class="settings-head">
    <h2 id="t-doctor">Doctor</h2>
    <button disabled={checking} onclick={runDoctor}>Run doctor again</button>
  </div>
  {#if store.claudeSetup}
    {@const setup = store.claudeSetup}
    <dl class="facts">
      <dt>Claude Code</dt>
      <dd class="mono truncate" title={setup.claude ?? ""}>{setup.claude ?? "Not found"}</dd>
      <dt>Signed in</dt>
      <dd class="truncate">{setup.email ?? "No"}</dd>
      {#if setup.configPath}
        <dt>Config</dt>
        <dd class="mono truncate" title={setup.configPath}>{setup.configPath}</dd>
      {/if}
      {#if setup.desktopDownload}
        <dt>Claude Desktop</dt>
        {#if setup.desktop}
          <dd class="mono truncate" title={setup.desktop}>{setup.desktop}</dd>
        {:else}
          <dd>
            Not found ·
            <button class="link" onclick={() => actions.downloadDesktop()}>Download from Anthropic</button>
          </dd>
        {/if}
      {/if}
    </dl>
    {#if setup.ready}
      <p class="ok" role="status"><Icon name="check" size={14} />Ready</p>
    {/if}
    {#each setup.problems as p (p.code)}
      <div class="problem">
        <strong class="warn-line"><Icon name="warning" size={14} />{p.message}</strong>
        <!-- The fix carries commands in backticks: odd segments are code. -->
        <p class="caption">{#each p.fix.split("`") as part, i}{#if i % 2}<code>{part}</code>{:else}{part}{/if}{/each}</p>
      </div>
    {/each}
    {#each setup.warnings ?? [] as w (w.provider + w.message)}
      <div class="problem">
        <strong class="warn-line"><Icon name="warning" size={14} />{providerName(w.provider)}: {w.message}</strong>
      </div>
    {/each}
  {:else}
    <p class="secondary status" role="status">Not checked yet</p>
  {/if}
  <p class="settings-note">
    haryx ai doctor: whether Claude Code is installed and signed in, and how to fix it. Claude Desktop is optional.
  </p>
</section>

<section class="settings-section" aria-labelledby="t-export">
  <div class="settings-head"><h2 id="t-export">Export</h2></div>
  <!-- Folded to one line: twenty accounts would push Export a screen down. -->
  <details class="accounts" bind:open={showExportAccounts}>
    <summary>
      <span class="chevron" aria-hidden="true"><Icon name="chevronRight" size={12} /></span>
      <span class="grow">Accounts</span>
      <span class="caption" role="status">{exportSummary}</span>
    </summary>
    {#each store.accounts as a (a.number)}
      <div class="setting indent">
        <label for="exp-{a.number}" class="truncate" title={a.email}>{a.number}: {middleTruncate(displayName(a), NAME_MAX)}</label>
        <span class="setting-control">
          <input
            id="exp-{a.number}"
            type="checkbox"
            role="switch"
            class="switch"
            checked={chosen.includes(a.number)}
            onchange={(e) => toggleExport(a.number, e.currentTarget.checked)}
          />
        </span>
      </div>
    {/each}
    <div class="setting-actions indent">
      <button onclick={() => (exportSlots = store.accounts.map((a) => a.number))}>Select all</button>
      <button onclick={() => (exportSlots = [])}>Select none</button>
    </div>
  </details>
  <SettingSwitch
    label="Full export"
    caption="Whole .claude.json and credentials, same-machine backup"
    checked={exportFull}
    onchange={(on) => (exportFull = on)}
  />
  <div class="setting-actions">
    <button disabled={!!store.busy || chosen.length === 0} onclick={exportAccounts}>Export…</button>
  </div>
  <p class="settings-note">Exports are plain JSON that includes login tokens. Keep the file somewhere safe or encrypt it.</p>
</section>

<section class="settings-section" aria-labelledby="t-import">
  <div class="settings-head"><h2 id="t-import">Import accounts</h2></div>
  <SettingSwitch
    label="Replace accounts that already exist"
    caption="Imports over an account with the same email instead of skipping it (--force)."
    checked={importForce}
    onchange={(on) => (importForce = on)}
  />
  <div class="setting-actions">
    <button disabled={!!store.busy} onclick={importAccounts}>Import accounts…</button>
    <button disabled={!!store.busy} onclick={importCswap} title="Copy the accounts stored by cswap into haryx">Import from cswap</button>
  </div>
</section>

<section class="settings-section" aria-labelledby="t-import-usage">
  <div class="settings-head"><h2 id="t-import-usage">Import usage</h2></div>
  <Setting
    label="Use imported readings for"
    caption="Imported readings stand in for this long, so this PC doesn't also poll the usage endpoint (--hold)."
    for="hold"
  >
    <select id="hold" bind:value={holdSeconds}>
      {#each HOLD_CHOICES as c (c.seconds)}<option value={c.seconds}>{c.label}</option>{/each}
    </select>
  </Setting>
  <div class="setting-actions">
    <button disabled={!!store.busy} onclick={importUsage}>Import usage from another machine…</button>
  </div>
  <p class="settings-note">Feed haryx ai list --json output from another machine so both don't poll the usage endpoint.</p>
</section>

<section class="settings-section" aria-labelledby="t-unclaimed">
  <div class="settings-head">
    <h2 id="t-unclaimed">Unclaimed credentials</h2>
    <button class="plain icon-btn" aria-label="Refresh unclaimed credentials" title="Refresh" disabled={unclaimedLoading} onclick={loadUnclaimed}>
      <Icon name="refresh" size={14} spinning={unclaimedLoading} />
    </button>
  </div>
  {#if unclaimedError}
    <div class="banner error" role="alert" title={unclaimedError.detail}>{unclaimedError.text}</div>
  {:else if unclaimed == null}
    <p class="secondary status" role="status">Loading…</p>
  {:else if unclaimed.length === 0}
    <p class="secondary status">None stashed</p>
  {:else}
    {#each unclaimed as u (u.id)}
      <div class="setting">
        <span class="setting-words">
          <span class="mono truncate">{u.id}</span>
          <span class="caption">Account {u.slot} · {u.reason}</span>
        </span>
        <span class="setting-control">
          <button class="mini destructive" disabled={!!store.busy} aria-label="Purge {u.id}" onclick={() => purgeEntry(u)}>Purge</button>
        </span>
      </div>
    {/each}
  {/if}
  <p class="settings-note">
    Safety copies of logins kept during a switch. HaryX never uses them on its own; purge one once its account signs in
    normally.
  </p>
</section>

<!-- Erasing sits last, in its own section, apart from the routine tools above it. -->
<section class="settings-section erase" aria-labelledby="t-purge">
  <div class="settings-head"><h2 id="t-purge">Erase</h2></div>
  <Setting
    label="Type {PURGE_WORD} to confirm"
    caption="Removes every stored account, backup and setting. Your current Claude Code login stays as it is."
    for="purge-word"
  >
    <input
      id="purge-word"
      bind:value={purgeText}
      placeholder={PURGE_WORD}
      autocomplete="off"
      onkeydown={(e) => {
        if (e.key === "Enter" && purgeText === PURGE_WORD && !store.busy) void purgeAll();
        if (e.key === "Escape") purgeText = "";
      }}
    />
  </Setting>
  <div class="setting-actions">
    <button class="destructive apart" disabled={purgeText !== PURGE_WORD || !!store.busy} onclick={purgeAll}>Purge all account data…</button>
  </div>
</section>

<style>
  /* Erasing sits last and apart from the routine tools above it. */
  .erase {
    margin-top: 44px;
  }
  .accounts {
    border-top: 1px solid var(--separator);
  }
  .accounts summary {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 8px 0;
    cursor: pointer;
    list-style: none;
  }
  .accounts summary::-webkit-details-marker {
    display: none;
  }
  .accounts summary .caption {
    color: var(--label-2);
  }
  .chevron {
    display: inline-flex;
    color: var(--label-2);
    transition: transform 120ms ease-out;
  }
  .accounts[open] .chevron {
    transform: rotate(90deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
  .setting-actions.indent {
    padding-left: 24px;
  }
  .icon-btn {
    display: inline-flex;
  }
  section p {
    margin: 0;
  }
  section p.settings-note {
    margin-top: 6px;
  }
  .status {
    padding: 8px 0;
    border-top: 1px solid var(--separator);
  }
  .mono {
    font-family: var(--font-mono);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .facts {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 0 16px;
    margin: 0;
  }
  .facts dt,
  .facts dd {
    padding: 8px 0;
    border-top: 1px solid var(--separator);
  }
  .facts dt {
    color: var(--label-2);
  }
  .facts dd {
    margin: 0;
    user-select: text;
  }
  .ok,
  .warn-line {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .ok {
    padding: 8px 0;
    border-top: 1px solid var(--separator);
    color: var(--cyan-text);
    font-weight: 600;
  }
  .warn-line {
    color: var(--amber-text);
  }
  .problem {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 0;
    border-top: 1px solid var(--separator);
  }
  .problem p {
    user-select: text;
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    color: var(--label);
    text-underline-offset: 2px;
    cursor: pointer;
    text-decoration: underline;
  }
  @media (forced-colors: active) {
    .accounts,
    .status,
    .facts dt,
    .facts dd,
    .ok,
    .problem {
      border-top-color: CanvasText;
    }
  }
</style>
