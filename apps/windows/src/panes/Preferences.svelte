<script lang="ts">
  import Icon from "../components/Icon.svelte";
  // The app's own preferences, as on macOS: starting with Windows and its look, the tray, and the
  // haryx command (which one runs, its upgrade, data folder and log, and its own settings). Everything
  // about AI accounts is in AI settings.
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { config } from "../lib/config.svelte";
  import { otherSections } from "../lib/settings";
  import { store } from "../lib/store.svelte";
  import { PROVIDERS } from "../lib/feed";
  import type { TerminalCommand, Theme } from "../lib/types";
  import ConfigRow from "../components/ConfigRow.svelte";

  const themes: { value: Theme; label: string }[] = [
    { value: "system", label: "System" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];

  /** Show or hide a provider on the AI pages and in the flyout; display only (auto-switch still runs). */
  function showProvider(id: string, show: boolean) {
    const hidden = (store.prefs?.providersHidden ?? []).filter((h) => h !== id);
    void store.savePrefs({ providersHidden: show ? hidden : [...hidden, id] });
  }

  /** The refresh choices macOS offers. */
  const REFRESH_CHOICES = [30, 60, 120, 300];

  let refreshChoices = $derived(
    store.prefs && !REFRESH_CHOICES.includes(store.prefs.refreshSeconds)
      ? [...REFRESH_CHOICES, store.prefs.refreshSeconds].sort((a, b) => a - b)
      : REFRESH_CHOICES,
  );
  const refreshLabel = (s: number) => (s < 60 ? `${s} seconds` : s === 60 ? "1 minute" : `${s / 60} minutes`);

  /** haryx's own look and update settings (ui.*, updates.*). */
  let cliSettings = $derived(otherSections(config.entries ?? []).find((s) => s.section === "commandLine"));

  async function chooseHaryx() {
    try {
      const file = await open({ title: "haryx.exe", filters: [{ name: "haryx", extensions: ["exe"] }] });
      if (typeof file === "string") await store.savePrefs({ haryxPath: file });
    } catch (e) {
      store.fail(e, "Couldn't choose haryx");
    }
  }

  const upgrade = () => store.run("Upgrading haryx", ["upgrade"]);

  /** The data folder, or haryx.log selected in it, in Explorer. */
  const reveal = (what: "store" | "log") =>
    api.reveal(what).catch((e) => store.fail(e, what === "log" ? "Couldn't show the log" : "Couldn't open the data folder"));

  /** Which haryx a new terminal runs: undefined while reading, null when the read failed. */
  let terminal = $state<TerminalCommand | null | undefined>(undefined);
  let addingToPath = $state(false);

  async function loadTerminal() {
    try {
      terminal = await api.terminalCommand();
    } catch (e) {
      terminal = null;
      store.fail(e, "Couldn't check which haryx a terminal runs");
    }
  }

  async function addToPath() {
    addingToPath = true;
    try {
      await api.addToPath();
      await loadTerminal();
      store.flash("haryx is on your PATH. Open a new terminal to use it.");
    } catch (e) {
      store.fail(e, "Couldn't add haryx to PATH");
    } finally {
      addingToPath = false;
    }
  }

  onMount(() => {
    if (!config.entries) void config.load();
    void loadTerminal();
  });
</script>

{#if store.prefs}
  {@const prefs = store.prefs}
  <section aria-labelledby="p-general">
    <h2 id="p-general">General</h2>
    <label class="check">
      <input type="checkbox" role="switch" class="switch" checked={prefs.launchAtLogin} onchange={(e) => store.savePrefs({ launchAtLogin: e.currentTarget.checked })} />
      Start HaryX when you sign in to Windows
    </label>
    <div class="field">
      <label for="theme">Theme</label>
      <select id="theme" value={prefs.theme} onchange={(e) => store.savePrefs({ theme: e.currentTarget.value as Theme })}>
        {#each themes as t (t.value)}<option value={t.value}>{t.label}</option>{/each}
      </select>
    </div>
  </section>

  <div class="hairline"></div>

  <section aria-labelledby="p-providers">
    <h2 id="p-providers">Providers</h2>
    {#each PROVIDERS as p (p.id)}
      <label class="check">
        <input
          type="checkbox"
          role="switch"
          class="switch"
          checked={!(prefs.providersHidden ?? []).includes(p.id)}
          onchange={(e) => showProvider(p.id, e.currentTarget.checked)}
        />
        <Icon name={p.id} size={14} />
        Show {p.name}
      </label>
    {/each}
    <p class="caption secondary">A provider shows once it has an account. Hiding one only hides it here, in the AI pages and the tray flyout: its accounts, and its auto-switch, keep working.</p>
  </section>

  <div class="hairline"></div>

  <section aria-labelledby="p-tray">
    <h2 id="p-tray">Tray</h2>
    <div class="field">
      <label for="refresh">Refresh usage every</label>
      <select
        id="refresh"
        value={String(prefs.refreshSeconds)}
        onchange={(e) => store.savePrefs({ refreshSeconds: Number(e.currentTarget.value) })}
      >
        {#each refreshChoices as s (s)}<option value={String(s)}>{refreshLabel(s)}</option>{/each}
      </select>
    </div>
    <label class="check" title="Replaces the HaryX mark with the active account's mascot, which walks while Claude runs.">
      <input type="checkbox" role="switch" class="switch" checked={prefs.trayMascot} onchange={(e) => store.savePrefs({ trayMascot: e.currentTarget.checked })} />
      Show animated mascot in the tray
    </label>
  </section>

  <div class="hairline"></div>

  <section aria-labelledby="p-cli">
    <h2 id="p-cli">Command line</h2>
    <div class="field">
      <span class="label">haryx</span>
      <span class="truncate value" title={store.cliPath ?? ""}>{store.cliPath ?? "not found"}</span>
      <button onclick={chooseHaryx}>Choose…</button>
      {#if prefs.haryxPath}<button class="plain" onclick={() => store.savePrefs({ haryxPath: null })}>Use PATH</button>{/if}
    </div>
    <div class="field">
      <span class="label">Terminal command</span>
      {#if terminal === undefined}
        <span class="value">Checking…</span>
      {:else if terminal === null}
        <span class="value">Unknown</span>
      {:else if terminal.ours}
        <span class="truncate value" title={terminal.runs ?? ""}>On PATH</span>
      {:else if !terminal.bundled}
        <span class="value" title="Install haryx with winget, npm or cargo">Not in this build</span>
      {:else if terminal.runs}
        <span class="truncate value" title={terminal.runs}>A new terminal runs {terminal.runs}</span>
        <button disabled={addingToPath} onclick={addToPath}>Put HaryX's first</button>
      {:else}
        <span class="value">Not on PATH</span>
        <button disabled={addingToPath} onclick={addToPath}>Add to PATH</button>
      {/if}
    </div>
    <div class="buttons">
      <button disabled={!!store.busy || !store.cliPath} onclick={upgrade}>Upgrade haryx</button>
      <button onclick={() => reveal("store")}>Open data folder</button>
      <button onclick={() => reveal("log")}>Show log</button>
    </div>
    {#if cliSettings}
      <div class="rules">
        {#each cliSettings.entries as entry (entry.key)}<ConfigRow {entry} />{/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h2 {
    font-size: 13px;
    font-weight: 600;
    margin: 0 0 4px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .field {
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 8px;
  }
  .field select {
    justify-self: start;
  }
  .label,
  .field label,
  .value {
    color: var(--label-2);
  }
  .buttons {
    display: flex;
    gap: 8px;
  }
  .rules {
    display: flex;
    flex-direction: column;
  }
</style>
