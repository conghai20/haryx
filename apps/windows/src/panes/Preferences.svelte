<script lang="ts">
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
  import Setting from "../components/Setting.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";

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

  /** Which haryx a new terminal runs, in words. */
  function terminalText(t: TerminalCommand | null | undefined): string {
    if (t === undefined) return "Checking…";
    if (t === null) return "Unknown";
    if (t.ours) return `On PATH: ${t.runs ?? "haryx"}`;
    if (!t.bundled) return "Not in this build. Install haryx with winget, npm or cargo.";
    if (t.runs) return `A new terminal runs ${t.runs}`;
    return "Not on PATH";
  }

  onMount(() => {
    if (!config.entries) void config.load();
    void loadTerminal();
  });
</script>

{#if store.prefs}
  {@const prefs = store.prefs}
  <section class="settings-section" aria-labelledby="p-general">
    <div class="settings-head"><h2 id="p-general">General</h2></div>
    <SettingSwitch
      label="Start HaryX when you sign in to Windows"
      caption="Opens in the tray, not as a window."
      checked={prefs.launchAtLogin}
      onchange={(on) => store.savePrefs({ launchAtLogin: on })}
    />
    <Setting label="Theme" caption="Light, dark, or follow Windows." for="theme">
      <select id="theme" value={prefs.theme} onchange={(e) => store.savePrefs({ theme: e.currentTarget.value as Theme })}>
        {#each themes as t (t.value)}<option value={t.value}>{t.label}</option>{/each}
      </select>
    </Setting>
  </section>

  <section class="settings-section" aria-labelledby="p-providers">
    <div class="settings-head"><h2 id="p-providers">Providers</h2></div>
    {#each PROVIDERS as p (p.id)}
      <SettingSwitch
        label="Show {p.name}"
        checked={!(prefs.providersHidden ?? []).includes(p.id)}
        onchange={(on) => showProvider(p.id, on)}
      />
    {/each}
    <p class="settings-note">A provider shows once it has an account. Hiding one only hides it here, in the AI pages and the tray flyout: its accounts, and its auto-switch, keep working.</p>
  </section>

  <section class="settings-section" aria-labelledby="p-tray">
    <div class="settings-head"><h2 id="p-tray">Tray</h2></div>
    <Setting label="Refresh usage every" caption="How often the app reads every account's usage." for="refresh">
      <select
        id="refresh"
        value={String(prefs.refreshSeconds)}
        onchange={(e) => store.savePrefs({ refreshSeconds: Number(e.currentTarget.value) })}
      >
        {#each refreshChoices as s (s)}<option value={String(s)}>{refreshLabel(s)}</option>{/each}
      </select>
    </Setting>
    <SettingSwitch
      label="Show animated mascot in the tray"
      caption="The active account's mascot walks while Claude runs. Costs a little CPU."
      checked={prefs.trayMascot}
      onchange={(on) => store.savePrefs({ trayMascot: on })}
    />
  </section>

  <section class="settings-section" aria-labelledby="p-cli">
    <div class="settings-head"><h2 id="p-cli">Command line</h2></div>
    <Setting label="haryx" caption={store.cliPath ?? "Not found"}>
      {#if prefs.haryxPath}<button class="plain" onclick={() => store.savePrefs({ haryxPath: null })}>Use PATH</button>{/if}
      <button onclick={chooseHaryx}>Choose…</button>
    </Setting>
    <Setting label="Terminal command" caption={terminalText(terminal)}>
      {#if terminal && !terminal.ours && terminal.bundled}
        <button disabled={addingToPath} onclick={addToPath}>{terminal.runs ? "Put HaryX's first" : "Add to PATH"}</button>
      {/if}
    </Setting>
    {#if cliSettings}
      {#each cliSettings.entries as entry (entry.key)}<ConfigRow {entry} />{/each}
    {/if}
    <div class="setting-actions">
      <button disabled={!!store.busy || !store.cliPath} onclick={upgrade}>Upgrade haryx</button>
      <button onclick={() => reveal("store")}>Open data folder</button>
      <button onclick={() => reveal("log")}>Show log</button>
    </div>
  </section>
{/if}
