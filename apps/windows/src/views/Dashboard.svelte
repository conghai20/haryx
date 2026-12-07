<script lang="ts">
  // The dashboard window: a sidebar in sections (Monitor, Automate, Set up, then HaryX) and the
  // selected pane.
  import { onMount, type Component as PaneComponent } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { store } from "../lib/store.svelte";
  import { haryxAccount } from "../lib/haryx.svelte";
  import { teams } from "../lib/team.svelte";
  import { api } from "../lib/api";
  import { actions } from "../lib/actions";
  import { ADD_TOKEN_ROUTE, OPEN_PANE_EVENT, REVEAL_ACCOUNT_EVENT, type PaneId } from "../lib/nav";
  import { dashboardShortcut, rovingTarget, slug } from "../lib/keys";
  import Icon, { type IconName } from "../components/Icon.svelte";
  import MenuButton, { type MenuSection } from "../components/MenuButton.svelte";
  import Lockup from "../components/Lockup.svelte";
  import AccountFooter from "../components/AccountFooter.svelte";
  import Accounts from "../panes/Accounts.svelte";
  import Sessions from "../panes/Sessions.svelte";
  import Usage from "../panes/Usage.svelte";
  import AutoSwitch from "../panes/AutoSwitch.svelte";
  import Wake from "../panes/Wake.svelte";
  import Mappings from "../panes/Mappings.svelte";
  import Profiles from "../panes/Profiles.svelte";
  import Tools from "../panes/Tools.svelte";
  import AiSettings from "../panes/AiSettings.svelte";
  import Preferences from "../panes/Preferences.svelte";
  import Account from "../panes/Account.svelte";
  import Team from "../panes/Team.svelte";
  import ShareDialog from "../components/ShareDialog.svelte";
  import About from "../panes/About.svelte";
  import GoogleAccounts from "../panes/GoogleAccounts.svelte";
  import GoogleUsage from "../panes/GoogleUsage.svelte";
  import CodexAccounts from "../panes/CodexAccounts.svelte";
  import CodexUsage from "../panes/CodexUsage.svelte";
  import { codex } from "../lib/codex.svelte";
  import { gemini } from "../lib/gemini.svelte";
  import { antigravity } from "../lib/antigravity.svelte";
  import { PROVIDER_KEY, loadProvider, saveProvider, type Provider } from "../lib/gemini";
  import ProviderTabs from "../components/ProviderTabs.svelte";

  // Sidebar sections, in the macOS app's order and words. Monitor, Automate and Set up hold the AI
  // panes (the `haryx ai` commands); later domains become siblings of them. `wide` panes (cards,
  // charts, file lists) use the whole width; form panes are 720px, centred.
  const groups = ["Monitor", "Automate", "Set up", "HaryX"] as const;
  const panes = [
    { id: "accounts", group: "Monitor", title: "Accounts", icon: "accounts", wide: true, component: Accounts },
    { id: "usage", group: "Monitor", title: "Usage", icon: "usage", wide: true, component: Usage },
    { id: "sessions", group: "Monitor", title: "Sessions", icon: "sessions", wide: true, component: Sessions },
    { id: "auto", group: "Automate", title: "Auto-switch", icon: "autoSwitch", wide: true, component: AutoSwitch },
    { id: "wake", group: "Automate", title: "Wake", icon: "wake", wide: false, component: Wake },
    { id: "mappings", group: "Automate", title: "Folder mappings", icon: "mappings", wide: false, component: Mappings },
    { id: "profiles", group: "Set up", title: "Setup profiles", icon: "profiles", wide: false, component: Profiles },
    { id: "settings", group: "Set up", title: "AI settings", icon: "settings", wide: false, component: AiSettings },
    { id: "tools", group: "Set up", title: "Backup & maintenance", icon: "backup", wide: false, component: Tools },
    // Reached from the sidebar footer, not listed.
    { id: "account", group: "", title: "HaryX account", icon: "account", wide: false, component: Account },
    { id: "team", group: "HaryX", title: "Team", icon: "team", wide: false, component: Team },
    { id: "preferences", group: "HaryX", title: "App preferences", icon: "preferences", wide: false, component: Preferences },
    { id: "about", group: "HaryX", title: "About & updates", icon: "about", wide: false, component: About },
  ] as const satisfies readonly { id: PaneId; icon: IconName; [k: string]: unknown }[];

  /** With another provider picked, the AI section holds only these, drawn by that provider's panes. */
  const PROVIDER_PANES: Record<Exclude<Provider, "claude">, Partial<Record<PaneId, PaneComponent>>> = {
    google: { accounts: GoogleAccounts, usage: GoogleUsage },
    codex: { accounts: CodexAccounts, usage: CodexUsage },
  };
  const AI_GROUPS: readonly string[] = ["Monitor", "Automate", "Set up"];

  let provider = $state<Provider>(loadProvider());

  function pick(p: Provider) {
    saveProvider(p);
    follow(p);
  }

  /** Show `p`'s panes, leaving a pane it does not have for Accounts. */
  function follow(p: Provider) {
    provider = p;
    if (p !== "claude" && AI_GROUPS.includes(current.group) && !PROVIDER_PANES[p][current.id]) selected = "accounts";
  }

  /** The panes the sidebar shows for the picked provider; app-level panes are always there. */
  let providerPanes = $derived(provider === "claude" ? null : PROVIDER_PANES[provider]);
  let visible = $derived(
    providerPanes ? panes.filter((p) => !AI_GROUPS.includes(p.group) || providerPanes?.[p.id]) : panes,
  );

  /** The Accounts toolbar's Switch menu: the same three ways macOS offers. */
  const switchMenu: MenuSection[] = [
    {
      heading: null,
      items: [
        { label: "Next account", detail: "Ctrl+]", onpick: () => actions.next() },
        { label: "Most headroom", detail: "Ctrl+Shift+]", onpick: () => actions.next("best") },
        { label: "Next available", onpick: () => actions.next("next-available") },
      ],
    },
  ];

  async function refresh() {
    if (provider === "google") return Promise.all([antigravity.refresh(), gemini.load()]);
    if (provider === "codex") return codex.load();
    try {
      await api.refresh();
    } catch (e) {
      store.fail(e, "Couldn't refresh");
    }
  }

  /** The panes the sidebar lists, in order: Ctrl+1..9 opens the first nine (Accounts to Backup). */
  let listed = $derived(visible.filter((p) => p.group !== ""));

  let navList = $state<HTMLElement>();

  /** Arrow keys, Home and End move focus through the sidebar; Enter or Space opens the pane. */
  function onNavKey(e: KeyboardEvent) {
    const items = navList ? [...navList.querySelectorAll<HTMLButtonElement>("button.item")] : [];
    const target = rovingTarget(e.key, items.indexOf(document.activeElement as HTMLButtonElement), items.length);
    if (target === null) return;
    e.preventDefault();
    items[target]?.focus();
  }

  /** The keyboard model shared with macOS: Ctrl+1..9 panes, Ctrl+] / Ctrl+Shift+] switch, Ctrl+R / F5 refresh. */
  function onWindowKey(e: KeyboardEvent) {
    const shortcut = dashboardShortcut(e);
    if (!shortcut) return;
    e.preventDefault();
    if (shortcut.kind === "pane") {
      const pane = listed[shortcut.index];
      if (pane) selected = pane.id;
    } else if (shortcut.kind === "switch") {
      if (provider === "claude" && !store.busy && store.accounts.length > 1) void actions.next(shortcut.strategy);
    } else {
      void refresh();
    }
  }

  let selected = $state<PaneId>("accounts");

  // Teams decide whether cards offer Share; they need a signed-in HaryX account (as macOS AppStore).
  $effect(() => {
    if (haryxAccount.signedIn) void teams.reload();
  });
  let current = $derived(panes.find((p) => p.id === selected) ?? panes[0]);
  let Component = $derived(providerPanes?.[current.id] ?? current.component);

  // Panes and accounts opened from the tray, the flyout or another pane are Claude's.
  function openPane(id: string | null) {
    if (id === ADD_TOKEN_ROUTE || panes.some((p) => p.id === id && AI_GROUPS.includes(p.group))) pick("claude");
    if (id === ADD_TOKEN_ROUTE) {
      selected = "accounts";
      store.addTokenRequested = true;
    } else if (panes.some((p) => p.id === id)) selected = id as PaneId;
  }

  function reveal(slot: number) {
    pick("claude");
    selected = "accounts";
    store.revealSlot = slot;
  }

  onMount(() => {
    // A window opened for a pane or an account starts there (it missed the events below).
    const params = new URLSearchParams(location.search);
    openPane(params.get("pane"));
    const slot = Number(params.get("account"));
    if (Number.isInteger(slot) && slot > 0) reveal(slot);
    const offs = [
      listen<string>("open-pane", (e) => openPane(e.payload)),
      listen<number>("reveal-account", (e) => reveal(e.payload)),
    ];
    const onLocal = (e: Event) => openPane((e as CustomEvent<string>).detail);
    const onReveal = (e: Event) => reveal((e as CustomEvent<number>).detail);
    window.addEventListener(OPEN_PANE_EVENT, onLocal);
    window.addEventListener(REVEAL_ACCOUNT_EVENT, onReveal);
    return () => {
      offs.forEach((off) => off.then((f) => f()));
      window.removeEventListener(OPEN_PANE_EVENT, onLocal);
      window.removeEventListener(REVEAL_ACCOUNT_EVENT, onReveal);
    };
  });
</script>

<!-- The flyout shares the pick: follow it when it changes there. -->
<svelte:window onkeydown={onWindowKey} onstorage={(e) => e.key === PROVIDER_KEY && follow(loadProvider())} />

<div class="dashboard">
  <nav aria-label="Sections">
    <div class="brand"><Lockup size={20} /></div>
    <div class="tabs"><ProviderTabs {provider} onpick={pick} /></div>
    <!-- One focus stop: Tab lands on the open pane, the arrows move between panes. -->
    <div class="sections" bind:this={navList} role="presentation" onkeydown={onNavKey}>
      {#each groups.filter((g) => visible.some((p) => p.group === g)) as group (group)}
        <h2 class="group caption tertiary" id="nav-{slug(group)}">{group}</h2>
        <ul aria-labelledby="nav-{slug(group)}">
          {#each visible.filter((p) => p.group === group) as pane (pane.id)}
            {@const n = listed.findIndex((p) => p.id === pane.id) + 1}
            <li>
              <button
                class="item"
                class:selected={pane.id === selected}
                tabindex={pane.id === selected ? 0 : -1}
                aria-current={pane.id === selected ? "page" : undefined}
                aria-keyshortcuts={n <= 9 ? `Control+${n}` : undefined}
                title={n <= 9 ? `${pane.title} (Ctrl+${n})` : pane.title}
                onclick={() => (selected = pane.id)}
              >
                <span class="icon"><Icon name={pane.icon} /></span>{pane.title}
                {#if pane.id === "sessions" && store.sessions.sessions.length > 0}
                  <span class="count caption">{store.sessions.sessions.length}</span>
                {/if}
                {#if pane.id === "auto" && store.autoRunning}<span class="dot" title="Running" aria-label="Running"></span>{/if}
                {#if pane.id === "about" && (store.update?.available || store.update?.state.phase === "ready")}
                  <!-- Neither cyan (live) nor amber (a warning): an update is quiet news. -->
                  <span class="dot notice" title="Update available" aria-label="Update available"></span>
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      {/each}
    </div>
    <div class="nav-footer"><AccountFooter onopen={() => (selected = "account")} /></div>
  </nav>

  <main>
    <!-- The title and banners line up with the pane: 720px and centred over a form pane. -->
    <div class="top" class:framed={!current.wide}>
      <header>
        <h1>{current.title}</h1>
        {#if store.busy}<span class="caption secondary" role="status">{store.busy}…</span>{/if}
        {#if provider === "claude" && selected === "accounts" && store.accounts.length > 0}
          <div class="tools">
            <MenuButton sections={switchMenu} ariaLabel="Switch account" title="Switch to another account (Ctrl+])" disabled={!!store.busy}>
              <Icon name="switch" />Switch
            </MenuButton>
            <button aria-label="Refresh accounts and usage" aria-keyshortcuts="Control+R F5" title={store.refreshing ? "Refreshing…" : "Refresh (Ctrl+R)"} disabled={store.refreshing} onclick={refresh}><Icon name="refresh" spinning={store.refreshing} /></button>
          </div>
        {/if}
      </header>
      {#if store.message}
        <div
          class="banner"
          class:error={store.message.error}
          role={store.message.error ? "alert" : "status"}
          title={store.message.detail}
        >
          <span>{store.message.text}</span>
          {#if store.message.error}
            <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={() => store.dismiss()}>
              <Icon name="close" size={12} />
            </button>
          {/if}
        </div>
      {/if}
      {#if provider === "claude" && store.error && !store.list}
        <div class="banner error" role="alert" title={store.error}>
          HaryX couldn't read your accounts. Check that the haryx command-line tool is installed, then refresh.
        </div>
      {/if}
    </div>
    <div class="pane">
      <div class="frame" class:wide={current.wide}>
        <Component />
      </div>
    </div>
  </main>
</div>

{#if teams.shareRequest}
  <ShareDialog account={teams.shareRequest} onclose={() => (teams.shareRequest = null)} />
{/if}

<style>
  .dashboard {
    display: grid;
    grid-template-columns: 200px 1fr;
    height: 100%;
  }
  nav {
    padding: 16px 8px;
    border-right: 1px solid var(--separator);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nav-footer {
    margin-top: auto;
    padding: 8px 0 0;
  }
  .brand {
    padding: 0 8px 12px;
  }
  .tabs {
    margin: 0 4px 8px;
  }
  .sections {
    display: flex;
    flex-direction: column;
  }
  .group {
    margin: 12px 8px 4px;
    font-weight: normal;
  }
  .sections ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    background: transparent;
    padding: 6px 8px;
  }
  /* Selection is the accent at 18%, never a ring (DESIGN.md). */
  .item.selected {
    background: var(--selected);
    font-weight: 600;
  }
  .icon {
    display: inline-flex;
    color: var(--label-2);
  }
  .item.selected .icon {
    color: var(--label);
  }
  .dot.notice {
    background: var(--label-2);
  }
  .count {
    margin-left: auto;
  }
  .item .dot {
    margin-left: auto;
  }
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 12px;
    padding: 20px 20px 8px;
  }
  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }
  .tools {
    margin-left: auto;
    display: flex;
    gap: 6px;
    align-self: center;
  }
  .tools button,
  .tools :global(button) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .top.framed {
    width: 100%;
    max-width: calc(720px + 40px);
    margin-inline: auto;
  }
  .top > .banner {
    margin: 0 20px 8px;
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .top > .banner > span {
    flex: 1;
  }
  .dismiss {
    padding: 2px 4px;
  }
  /* Form panes: the form at most 720px wide and centred in a full-width scroll area (same as
     macOS paneFrame). Data panes (cards, charts, file lists) use the whole width. */
  .frame {
    max-width: 720px;
    margin-inline: auto;
  }
  .frame.wide {
    max-width: none;
  }
  .pane {
    flex: 1;
    overflow: auto;
    padding: 8px 20px 20px;
  }
</style>
