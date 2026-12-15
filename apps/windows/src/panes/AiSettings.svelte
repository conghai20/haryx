<script lang="ts">
  // AI settings: everything about AI accounts, the app's and haryx's own (`haryx config`) in plain
  // words, grouped by task as on macOS: usage reading, notifications, usage history, terminal, run.
  // The auto-switch rules live in Auto-switch only; the app itself (tray, theme, the haryx command
  // and its own settings) is in App preferences. Every control saves as it changes.
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { actions } from "../lib/actions";
  import { api } from "../lib/api";
  import { config } from "../lib/config.svelte";
  import { openPane } from "../lib/nav";
  import { otherSections, SECTION_ORDER, type SettingSection } from "../lib/settings";
  import { store } from "../lib/store.svelte";
  import { describeError } from "../lib/errors";
  import { LIVE_USAGE_UNREADABLE, liveUsageCaption } from "../lib/text";
  import type { Prefs, StatuslineStatus, TerminalId } from "../lib/types";
  import ConfigRow from "../components/ConfigRow.svelte";

  /** The shells a Windows Terminal tab can run (the Rust side's TAB_SHELLS). */
  const TAB_SHELLS: TerminalId[] = ["pwsh", "powershell", "cmd"];

  // The macOS words for each notification (NotifyToggle).
  const notifications: { key: keyof Prefs; label: string }[] = [
    { key: "notifySwitched", label: "Account switched" },
    { key: "notifyUsage", label: "Usage reaches 80% / 95% or is on pace to run out" },
    { key: "notifyLogin", label: "Re-login needed, login expiring, plan expired" },
    { key: "notifyReset", label: "Exhausted account is ready again" },
    { key: "notifySession", label: "Claude session finished (ran 1 min or longer) or needs you" },
    { key: "notifyAutoSwitch", label: "Auto-switch problems (quarantine, all exhausted, errors)" },
    { key: "notifyBrain", label: "Second brain conflict, sync keeps failing, sign-in needed" },
    { key: "notifyUpdate", label: "A HaryX update is available or ready to install" },
  ];

  let sections = $derived(otherSections(config.entries ?? []));
  const cliSection = (id: string) => sections.find((s) => s.section === id);
  /** A newer CLI's groups this page doesn't place yet: after the known ones. Command line is in App preferences. */
  let otherGroups = $derived(sections.filter((s) => !SECTION_ORDER.includes(s.section)));
  /** `haryx ai doctor` found no Claude Desktop (a CLI that does not check it says nothing). */
  let desktopMissing = $derived(!!store.claudeSetup?.desktopDownload && !store.claudeSetup.desktop);

  function setDesktopPerAccount(on: boolean) {
    store.savePrefs({ desktopPerAccount: on });
    if (on) void store.checkClaudeSetup();
  }
  let shells = $derived(store.terminals.filter((t) => TAB_SHELLS.includes(t.id)));

  async function chooseFolder() {
    try {
      const folder = await open({ directory: true, title: "Folder Claude starts in" });
      if (typeof folder === "string") await store.savePrefs({ claudeFolder: folder });
    } catch (e) {
      store.fail(e, "Couldn't choose a folder");
    }
  }

  async function testNotification() {
    try {
      await api.notifyTest();
    } catch (e) {
      store.fail(e, "Couldn't send the test notification");
    }
  }

  /** Live usage from Claude Code's statusline (`haryx ai statusline`). */
  let live = $state<StatuslineStatus | null>(null);
  /** Why the status could not be read: shown in place of "Checking…", which would never end. */
  let liveError = $state<string | null>(null);
  let liveWorking = $state(false);

  async function loadLive() {
    try {
      live = await api.json<StatuslineStatus>(["ai", "statusline", "status", "--json"]);
      liveError = null;
    } catch (e) {
      live = null;
      liveError = describeError(e).detail;
    }
  }

  async function setLive(on: boolean) {
    liveWorking = true;
    try {
      live = await api.json<StatuslineStatus>(["ai", "statusline", on ? "install" : "uninstall", "--json"]);
      liveError = null;
      store.flash(on ? "Live usage on: sessions pick it up on their next update" : "Live usage off");
    } catch (e) {
      store.fail(e, "Couldn't change live usage");
    } finally {
      liveWorking = false;
    }
  }

  onMount(() => {
    void config.load();
    void loadLive();
  });
</script>

{#snippet cliRows(s: SettingSection | undefined)}
  {#if s}
    <div class="rules">
      {#each s.entries as entry (entry.key)}<ConfigRow {entry} />{/each}
    </div>
  {/if}
{/snippet}

{#snippet cliSectionBlock(s: SettingSection | undefined)}
  {#if s}
    <section class="settings-section" aria-labelledby="s-{s.section}">
      <div class="settings-head"><h2 id="s-{s.section}">{s.title}</h2></div>
      {@render cliRows(s)}
    </section>
  {/if}
{/snippet}

{#if config.error}
  <div class="banner error" role="alert" title={config.errorDetail ?? ""}>
    <span>{config.error}</span>
    <button class="mini" onclick={() => config.load()}>Try again</button>
  </div>
{:else if !config.entries}
  <p class="secondary status" role="status">Reading haryx's settings…</p>
{/if}

{#if store.prefs}
  {@const prefs = store.prefs}
  <section class="settings-section" aria-labelledby="s-live">
    <div class="settings-head"><h2 id="s-live">Live usage</h2></div>
    <div class="setting">
      <div class="setting-words">
        <label for="live-usage">Live usage from Claude Code</label>
        <span class="caption" title={liveError ?? undefined}>{liveError ? LIVE_USAGE_UNREADABLE : liveUsageCaption(live)}</span>
      </div>
      <input
        id="live-usage"
        type="checkbox"
        role="switch"
        class="switch"
        checked={live?.installed ?? false}
        disabled={!live || liveWorking}
        onchange={(e) => setLive(e.currentTarget.checked)}
      />
    </div>
    <p class="settings-note">
      Claude Code reads your usage from every reply it gets. With this on, its statusline hands that to HaryX, so the
      account a session runs on is current without asking the usage endpoint. Near your switch line, HaryX still asks it
      after a minute with no new reading: a session that hits its limit gets no more replies to read from. Sessions pick
      it up on their next update.
    </p>
  </section>

  {@render cliSectionBlock(cliSection("usage"))}

  <section class="settings-section" aria-labelledby="s-notify">
    <div class="settings-head"><h2 id="s-notify">Notifications</h2></div>
    {#each notifications as n (n.key)}
      <div class="setting">
        <label for="n-{n.key}">{n.label}</label>
        <input
          id="n-{n.key}"
          type="checkbox"
          role="switch"
          class="switch"
          checked={Boolean(prefs[n.key])}
          onchange={(e) => store.savePrefs({ [n.key]: e.currentTarget.checked })}
        />
      </div>
    {/each}
    <div class="setting-actions"><button onclick={testNotification}>Send test notification</button></div>
  </section>

  {@render cliSectionBlock(cliSection("history"))}

  <section class="settings-section" aria-labelledby="s-terminal">
    <div class="settings-head"><h2 id="s-terminal">Terminal</h2></div>
    <div class="setting">
      <label for="terminal">Open terminals in</label>
      <select
        id="terminal"
        value={prefs.terminal ?? ""}
        onchange={(e) => store.savePrefs({ terminal: (e.currentTarget.value || null) as TerminalId | null })}
      >
        <option value="">First available</option>
        {#each store.terminals as t (t.id)}<option value={t.id}>{t.title}</option>{/each}
      </select>
    </div>
    <div class="setting">
      <div class="setting-words">
        <label for="shell">Shell</label>
        <span class="caption">For Windows Terminal tabs. The other terminals are their own shell.</span>
      </div>
      <select
        id="shell"
        value={prefs.shell ?? ""}
        disabled={prefs.terminal != null && prefs.terminal !== "windows-terminal"}
        onchange={(e) => store.savePrefs({ shell: (e.currentTarget.value || null) as TerminalId | null })}
      >
        <option value="">Automatic (PowerShell 7 first)</option>
        {#each shells as t (t.id)}<option value={t.id}>{t.title}</option>{/each}
      </select>
    </div>
    <div class="setting">
      <span class="setting-words">
        <span>Default folder</span>
        <span class="caption truncate" title={prefs.claudeFolder ?? ""}>{prefs.claudeFolder ?? "Home folder"}</span>
      </span>
      <span class="setting-control">
        {#if prefs.claudeFolder}<button class="plain" onclick={() => store.savePrefs({ claudeFolder: null })}>Reset</button>{/if}
        <button onclick={chooseFolder}>Choose…</button>
      </span>
    </div>
    <div class="setting-actions"><button onclick={() => actions.terminal({ kind: "shell" })}>Test: open a new shell</button></div>
    {#if prefs.terminal === "warp"}
      <p class="settings-note">
        Warp opens through a launch configuration in Warp's data folder and uses its own shell setting (the Shell choice
        above doesn't apply).
      </p>
    {/if}
  </section>

  <section class="settings-section" aria-labelledby="s-desktop">
    <div class="settings-head"><h2 id="s-desktop">Claude Desktop</h2></div>
    <div class="setting">
      <div class="setting-words">
        <label for="desktop-per-account">Claude Desktop per account</label>
        <span class="caption">
          Each account card gets a Desktop button. Each account's Desktop opens on its own folder, next to the others, with
          its own taskbar button.
        </span>
      </div>
      <input
        id="desktop-per-account"
        type="checkbox"
        role="switch"
        class="switch"
        checked={prefs.desktopPerAccount}
        onchange={(e) => setDesktopPerAccount(e.currentTarget.checked)}
      />
    </div>
    {#if prefs.desktopPerAccount && desktopMissing}
      <p class="caption desktop-missing" role="status">
        Claude Desktop is not installed.
        <button class="link" onclick={() => actions.downloadDesktop()}>Download Claude Desktop from Anthropic</button>
      </p>
    {/if}
  </section>

  {@render cliSectionBlock(cliSection("run"))}
  {#each otherGroups as s (s.section)}{@render cliSectionBlock(s)}{/each}
{/if}

{#if config.entries}
  <p class="settings-note footer">
    Auto-switch rules are in <button class="link" onclick={() => openPane("auto")}>Auto-switch</button>. Unknown keys and
    hand edits in <span title={config.path ?? ""}>haryx's settings file</span> are kept.
  </p>
{/if}

<style>
  .rules {
    display: flex;
    flex-direction: column;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
  }
  .banner span {
    flex: 1;
  }
  .status {
    margin-bottom: 12px;
  }
  .footer {
    margin-top: 28px;
  }
  .desktop-missing {
    color: var(--amber-text);
  }
  .link {
    background: none;
    padding: 0;
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  p {
    margin: 0;
  }
</style>
