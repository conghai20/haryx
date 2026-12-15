<script lang="ts">
  // The tray flyout (the macOS menu bar panel): the header, then one compact row per shown provider
  // (its in-use account's mascot, the provider, the account and its tightest window). One row is open
  // at a time and expands into that provider's body. Claude's: the active account's tide reading, the
  // other accounts as an almanac with "Use" and a per-row action menu, the last auto-switch event and
  // the footer actions. Opening the flyout refreshes the open provider only.
  import { actions } from "../lib/actions";
  import { api } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import ClaudeSetupBanner from "../components/ClaudeSetupBanner.svelte";
  import { accountGroups, groupNames, groupSections, groupsInUse, isInGroup, listSections } from "../lib/groups";
  import { bestTarget, exhausted, resting } from "../lib/handoff";
  import { claudeLimitNote, readingCue } from "../lib/limit";
  import { logClock } from "../lib/autoLog";
  import {
    FIVE_HOUR_S,
    HIGH_PCT,
    SEVEN_DAY_S,
    displayName,
    middleEllipsis,
    needsRelogin,
    paceLine,
    pctLabel,
    plansVary,
    rowName,
    runOutLabel,
    shortName,
    statusNote,
    tier,
    canRelogin,
    weekIsTighter,
  } from "../lib/tide";
  import type { Account } from "../lib/types";
  import Icon from "../components/Icon.svelte";
  import MenuButton, { type MenuSection } from "../components/MenuButton.svelte";
  import { sectionMenu } from "../lib/dashboardSections";
  import ProviderPanelBody from "../components/ProviderPanelBody.svelte";
  import BrainFlyoutRow from "../components/BrainFlyoutRow.svelte";
  import { addItems } from "../lib/addActions";
  import { addRoute } from "../lib/addMenu";
  import { antigravity } from "../lib/antigravity.svelte";
  import { codex } from "../lib/codex.svelte";
  import { gemini } from "../lib/gemini.svelte";
  import { feed } from "../lib/feed.svelte";
  import { hasUsage, providerName, tightestWindow } from "../lib/feed";
  import { AUTO_SWAP_PROVIDERS, SWAP_DEFAULT_THRESHOLD, autoHelp, isSwapProvider } from "../lib/swap";
  import { swap } from "../lib/swap.svelte";
  import { resetLabel } from "../lib/antigravity";
  import { moodOf, seedOf } from "../lib/accountActions";

  /** One row per shown provider with accounts; Claude alone before there is anything to show. */
  let rows = $derived(feed.shown);
  let open = $derived(rows.includes(feed.openRow) ? feed.openRow : (rows[0] ?? "claude"));

  function toggle(id: string) {
    feed.setOpenRow(id);
    if (id === "claude") return void api.refresh();
    void feed.refresh([id]);
    // The body's "not installed" line.
    if (id === "codex") void codex.checkDoctor();
    else if (id === "gemini") void gemini.checkDoctor();
    else if (id === "antigravity") void antigravity.checkDoctor();
  }

  let refreshing = $derived(open === "claude" ? store.refreshing : feed.loading);
  function refresh() {
    if (open === "claude") return void api.refresh();
    void feed.refresh([open], true);
    if (open === "codex") void codex.loadAuto();
  }

  // The ＋ menu: the open provider's ways in. A dialog opens on the dashboard: typing a key or
  // running a sign-in would hide the flyout (it hides when it loses focus).
  /** The header's More menu (macOS MenuBarPanel): the dashboard, Claude's switch strategies, Quit. */
  let moreMenu = $derived<MenuSection[]>([
    { heading: null, items: [{ label: "Open dashboard", onpick: () => api.openDashboard() }] },
    ...(open === "claude"
      ? [
          {
            heading: "Switch",
            items: [
              { label: "Next account", onpick: () => actions.next(), disabled: !!store.busy },
              { label: "Most headroom", onpick: () => actions.next("best"), disabled: !!store.busy },
              { label: "Next available", onpick: () => actions.next("next-available"), disabled: !!store.busy },
            ],
          },
        ]
      : []),
    { heading: null, items: [{ label: "Quit HaryX", onpick: () => api.quit() }] },
  ]);
  let addMenu = $derived([{ heading: null, items: addItems(open, (r) => api.openDashboard(addRoute(r))) }]);
  import Lockup from "../components/Lockup.svelte";
  import Mascot from "../components/Mascot.svelte";
  import TideStaff from "../components/TideStaff.svelte";

  let active = $derived(store.active);
  // The tighter limit leads (macOS ActiveTide): the 5-hour window, or the week once it is tighter,
  // so a week at 99% never sits under a 46% figure. The other window is the small line under it.
  let five = $derived(active?.usage?.fiveHour ?? null);
  let week = $derived(active?.usage?.sevenDay ?? null);
  let weekLeads = $derived(weekIsTighter(active?.usage));
  let lead = $derived(weekLeads ? week : five);
  let leadS = $derived(weekLeads ? SEVEN_DAY_S : FIVE_HOUR_S);
  let small = $derived(weekLeads ? five : week);
  let smallS = $derived(weekLeads ? FIVE_HOUR_S : SEVEN_DAY_S);
  let leadTier = $derived(tier(lead, leadS, store.now));
  let leadClock = $derived(weekLeads ? (week?.resetsAt ? runOutLabel(week.resetsAt) : null) : (five?.clock ?? null));
  let smallWarn = $derived((small?.pct ?? 0) >= HIGH_PCT);
  let pace = $derived(paceLine(lead, store.now, leadS));
  // Each group once with switch order inside it; accounts held out of rotation are never next, so
  // they fold into one line at the bottom (macOS NextInLine).
  let sections = $derived(listSections(store.others.filter((a) => !a.disabled), active ?? null));
  let heldOut = $derived(store.others.filter((a) => a.disabled));
  let showHeldOut = $state(false);
  let showsPlan = $derived(plansVary(store.accounts));
  /** Middle-cut row names: local parts often differ only at the end ("…claude03"). */
  // ponytail: a character count, not a measured width; measure the cell if names still clip.
  const ROW_NAME_CHARS = 18;
  let running = $derived(active ? store.runningFor(active) : 0);
  // The best account, not the first row: every row already has its own Use (macOS QuickActions).
  let best = $derived(bestTarget(store.accounts, active?.number ?? null));
  let terminalOpen = $state(false);
  /** The account row whose action menu is open. */
  let rowMenu = $state<number | null>(null);

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    if (rowMenu != null || terminalOpen) {
      rowMenu = null;
      terminalOpen = false;
    } else api.hideFlyout();
  }

  function rowAction(run: () => Promise<unknown>) {
    rowMenu = null;
    run().catch((e) => store.flash(String(e), true));
  }

  function terminalAction(run: () => Promise<unknown>) {
    terminalOpen = false;
    run().catch((e) => store.flash(String(e), true));
  }
</script>

<!-- Each time the flyout opens (it takes focus), refresh the open provider only; the others keep
     their last reading. Claude's store keeps itself current. -->
<svelte:window onkeydown={onKey} onfocus={() => open !== "claude" && void feed.refresh([open])} />

{#snippet providerRow(id: string)}
  {@const a = id === "claude" ? null : feed.inUse(id)}
  {@const w = id === "claude" ? (weekLeads ? week : five) : tightestWindow(a?.windows ?? [])}
  {@const clock = id === "claude" ? leadClock ?? lead?.countdown : resetLabel(a?.windows ? (tightestWindow(a.windows)?.resetsAt ?? null) : null)}
  {@const name = id === "claude" ? (active ? rowName(active, store.accounts) : "") : (a?.label ?? "")}
  <button class="provider-row" class:open={id === open} aria-expanded={id === open} onclick={() => toggle(id)}>
    {#if id === "claude"}
      {#if active}<Mascot account={active} size={18} />{:else}<span class="no-mascot"></span>{/if}
    {:else if a}
      <Mascot seed={seedOf(a)} mood={moodOf(a)} provider={id} size={18} />
    {:else}<span class="no-mascot"></span>{/if}
    <span class="provider-name">{providerName(id, feed.feed)}</span>
    <span class="truncate secondary account" title={name}>{middleEllipsis(name, ROW_NAME_CHARS)}</span>
    <span class="num" class:warn-text={(w?.pct ?? 0) >= HIGH_PCT}>{hasUsage(id) ? pctLabel(w?.pct) : ""}</span>
    <span class="num tertiary clock-col">{clock ?? ""}</span>
  </button>
{/snippet}

{#snippet accountRow(a: Account)}
  {@const f = a.usage?.fiveHour}
  {@const w = a.usage?.sevenDay}
  <!-- Only an account held out of rotation is dimmed; one at its limit keeps its red figure. -->
  <div class="grid row-item" class:off={a.disabled}>
    <button
      class="identity plain"
      title={a.email}
      aria-haspopup="menu"
      aria-expanded={rowMenu === a.number}
      onclick={() => (rowMenu = rowMenu === a.number ? null : a.number)}
    >
      <Mascot account={a} size={18} />
      <span class="truncate">
        {middleEllipsis(rowName(a, store.accounts), ROW_NAME_CHARS)}
        {#if showsPlan && a.plan?.label}<span class="caption tertiary">{a.plan.label}</span>{/if}
      </span>
    </button>
    <span class="num" class:warn-text={(f?.pct ?? 0) >= HIGH_PCT}>{pctLabel(f?.pct)}</span>
    <span class="num" class:warn-text={(w?.pct ?? 0) >= HIGH_PCT}>{pctLabel(w?.pct)}</span>
    <span class="num tertiary">{f?.clock ?? f?.countdown ?? ""}</span>
    <!-- Neutral and shown on row hover or focus: the footer's Switch is the one prominent action. -->
    <button
      class="mini use"
      disabled={!!store.busy || resting(a)}
      title={exhausted(a) ? `${displayName(a)}: ${(claudeLimitNote(a, store.now) ?? "at limit").toLowerCase()}` : undefined}
      onclick={() => actions.use(a)}
      aria-label="Use {displayName(a)}">Use</button
    >
  </div>
  {#if rowMenu === a.number}
    <!-- macOS AccountActionMenu: Info, Sign In Again, Switch, Force Switch, Group, Remove. -->
    <div class="menu row-menu" role="menu" aria-label="{displayName(a)} actions">
      <button role="menuitem" onclick={() => rowAction(() => api.openDashboard("accounts", a.number))}>Info</button>
      {#if canRelogin(a)}
        <div class="sep" role="separator"></div>
        <button role="menuitem" onclick={() => rowAction(() => actions.signIn(a))}>Sign in again…</button>
      {/if}
      <div class="sep" role="separator"></div>
      <button role="menuitem" disabled={a.active || !!store.busy} onclick={() => rowAction(() => actions.use(a))}>Switch</button>
      <!-- Named and confirmed as in the inspector: it skips backing up the current login. -->
      <button role="menuitem" disabled={!!store.busy} onclick={() => rowAction(() => actions.forceUse(a))}
        >Switch Without Saving Current Login…</button
      >
      <div class="sep" role="separator"></div>
      <p class="caption tertiary menu-head" aria-hidden="true">Groups</p>
      {#each groupNames(store.accounts) as name (name)}
        {@const member = isInGroup(a, name)}
        <button
          role="menuitemcheckbox"
          aria-checked={member}
          disabled={!!store.busy}
          onclick={() => rowAction(() => (member ? actions.removeFromGroup(a, name) : actions.addToGroup(a, name)))}
          >{member ? "✓ " : ""}{name}</button
        >
      {/each}
      <!-- The flyout has no room for the New Group dialog: it opens the dashboard on this account,
           whose details panel has its Groups field. -->
      <button role="menuitem" onclick={() => rowAction(() => api.openDashboard("accounts", a.number))}>New Group…</button>
      {#if accountGroups(a).length > 1}
        <button role="menuitem" disabled={!!store.busy} onclick={() => rowAction(() => actions.clearGroups(a))}>Remove from All Groups</button>
      {/if}
      <div class="sep" role="separator"></div>
      <button role="menuitem" disabled={!!store.busy} onclick={() => rowAction(() => actions.remove(a))}>Remove…</button>
    </div>
  {/if}
{/snippet}

{#snippet claudeBody()}
  <ClaudeSetupBanner compact />
  {#if active}
    <section class="active" aria-label="Active account">
      <div class="row">
        <Mascot account={active} size={36} />
        <div class="name truncate" title={active.email}>
          <strong>{displayName(active)}</strong>
          {#if active.plan?.label}<span class="badge">{active.plan.label}</span>{/if}
        </div>
        {#if running > 0}
          <span class="caption running"><span class="dot"></span> {running} running</span>
        {/if}
      </div>
      <div class="reading">
        <span class="display big" class:warn={leadTier === "warn"} class:limit={leadTier === "limit"}>
          {pctLabel(lead?.pct)}
        </span>
        <span class="secondary figure"
          >{weekLeads ? "of weekly limit" : "of 5-hour window"}{#if readingCue(lead?.pct, false)}<span class:warn-text={leadTier === "warn"} class:limit-text={leadTier === "limit"}
              >{" · "}{readingCue(lead?.pct, false)}</span
            >{/if}</span
        >
        <span class="spacer"></span>
        {#if leadClock ?? lead?.countdown}
          <span class="clock display">{leadClock ?? lead?.countdown}</span>
        {:else}
          <!-- A window with no reset has not started. -->
          <span class="caption secondary">starts on first use</span>
        {/if}
      </div>
      <TideStaff window={lead} windowS={leadS} now={store.now} height={6} label={weekLeads ? "Weekly usage" : "5-hour usage"} />
      <div class="caption pace">
        {#if pace}<span class:warn-text={pace.warn}>{pace.text}</span>{/if}
        {#if lead?.countdown}<span class="secondary"> · resets in {lead.countdown}</span>{/if}
      </div>
      <div class="caption week-line">
        <span class:warn-text={smallWarn}>{weekLeads ? "5-hour" : "Week"} {pctLabel(small?.pct)}</span>
        {#if small?.countdown}<span class="secondary"> · resets in {small.countdown}</span>{/if}
      </div>
      <TideStaff window={small} windowS={smallS} now={store.now} height={3} label={weekLeads ? "5-hour usage" : "Weekly usage"} />
      {#if statusNote(active)}
        <div class="caption note">{statusNote(active)}</div>
      {/if}
      {#if needsRelogin(active)}
        <button class="primary sign-in" onclick={() => actions.signIn(active)}>Sign in again</button>
      {/if}
    </section>
  {:else if store.error}
    <div class="banner error" role="alert">{store.error}</div>
  {:else}
    <p class="secondary empty">No accounts yet. Sign in with your Claude account to add it, or add another AI tool's account with ＋.</p>
  {/if}

  <div class="hairline"></div>

  <section class="almanac" aria-label="Next in line">
    <div class="grid head caption secondary">
      <span>Next in line</span><span class="num">5h</span><span class="num">7d</span><span class="num">Resets</span><span></span>
    </div>
    <div class="rows">
      {#each sections as section, i (section.key)}
        <!-- "Ungrouped" right under "Next in line" was two labels before the first row. -->
        {#if groupsInUse(store.accounts) && !(i === 0 && section.name == null)}
          <p class="caption secondary group-row" role="heading" aria-level="3">{section.name ?? "Ungrouped"}</p>
        {/if}
        {#each section.accounts as a (a.number)}{@render accountRow(a)}{/each}
      {/each}
      {#if heldOut.length > 0}
        <button
          class="plain caption secondary held-toggle"
          aria-expanded={showHeldOut}
          title="Auto-switch never moves to these accounts."
          onclick={() => (showHeldOut = !showHeldOut)}
        >
          <span class="chevron" class:open={showHeldOut} aria-hidden="true"><Icon name="chevronRight" size={12} /></span>
          Out of rotation ({heldOut.length})
        </button>
        {#if showHeldOut}
          {#each heldOut as a (a.number)}{@render accountRow(a)}{/each}
        {/if}
      {/if}
      {#if store.others.length === 0}
        <p class="caption tertiary">No other accounts.</p>
      {/if}
    </div>
  </section>

  {#if store.stuck.length > 0}
    {@const target = bestTarget(store.accounts, store.stuck[0]?.account ?? null)}
    {#if target}
      <div class="update caption stuck-row">
        <span class="truncate">
          {store.stuck.length === 1 ? "1 session" : `${store.stuck.length} sessions`} stopped on account
          {[...new Set(store.stuck.map((s) => s.account))].join(", ")}
        </span>
        <button
          onclick={() => store.stuck.forEach((s) => actions.continueSession(s.session.pid, target.number, s.session.cwd))}
        >Continue on {target.number}</button>
      </div>
    {/if}
  {/if}
  {#if store.lastAutoEvent}
    <p class="caption event truncate" title={store.lastAutoEvent.summary}>
      {#if logClock(store.lastAutoEvent.ts)}{logClock(store.lastAutoEvent.ts)}&ensp;{/if}{store.lastAutoEvent.summary}
    </p>
  {/if}
  <footer>
    <button
      class="primary switch"
      disabled={!!store.busy}
      title={best ? `Switch to ${best.email}, the account with most headroom` : "Switch to the account with most headroom"}
      onclick={() => (best ? actions.use(best) : actions.next())}
    >
      {best ? `Switch to ${shortName(best)}` : "Switch"}
    </button>
    <div class="split">
      <button title="Terminal" aria-label="Terminal" onclick={() => (active ? actions.runAs(active) : actions.terminal({ kind: "claude" }))}><Icon name="terminal" size={14} /></button>
      <button aria-label="More terminal actions" aria-expanded={terminalOpen} onclick={() => (terminalOpen = !terminalOpen)}>▾</button>
      {#if terminalOpen}
        <div class="menu" role="menu">
          <button role="menuitem" onclick={() => actions.terminal({ kind: "shell" })}>New shell</button>
          <button role="menuitem" onclick={() => actions.terminal({ kind: "claude" })}>Claude (active account)</button>
          {#if groupsInUse(store.accounts)}
            {#each groupSections(store.accounts) as section (section.key)}
              <p class="caption tertiary menu-head">{section.name ?? "Ungrouped"}</p>
              {#each section.accounts as a (a.number)}
                <button role="menuitem" onclick={() => actions.runAs(a)}>Claude as {displayName(a)}</button>
              {/each}
            {/each}
          {:else}
            {#each store.accounts as a (a.number)}
              <button role="menuitem" onclick={() => actions.runAs(a)}>Claude as {displayName(a)}</button>
            {/each}
          {/if}
          <button role="menuitem" onclick={() => terminalAction(() => actions.runInFolder(null))}>Claude in folder…</button>
          {#if store.mappings.length > 0}
            <div class="sep" role="separator"></div>
            <p class="caption tertiary menu-head">Mapped folders</p>
            {#each store.mappings as m (m.path)}
              <button role="menuitem" class="truncate" title={m.path} onclick={() => actions.terminal({ kind: "run-mapped" }, m.path)}>{m.path}</button>
            {/each}
          {/if}
          <div class="sep" role="separator"></div>
          <button role="menuitem" onclick={() => terminalAction(() => actions.signIn(null))}>Sign In New Account…</button>
        </div>
      {/if}
    </div>
  </footer>
{/snippet}

<main class="flyout">
  <header>
    <Lockup size={18} />
    <!-- A switch, as on macOS: it reads as a control and shows its state. Claude's moves the active
         account; Antigravity's picks the account a run starts as. Gemini has none. -->
    {#if open === "claude"}
    <button
      class="plain caption auto"
      class:on={store.autoRunning}
      role="switch"
      aria-checked={store.autoRunning}
      title={store.autoRunning ? "Stop auto-switch" : "Start auto-switch"}
      onclick={() => store.toggleAuto()}
    ><span class="track" aria-hidden="true"><span class="knob"></span></span>Auto-switch</button>
    {:else if open === "antigravity"}
    <button
      class="plain caption auto"
      class:on={antigravity.autoSwitch}
      role="switch"
      aria-checked={antigravity.autoSwitch}
      title="Run without an account starts as the one with the most quota left"
      onclick={() => antigravity.setAutoSwitch(!antigravity.autoSwitch)}
    ><span class="track" aria-hidden="true"><span class="knob"></span></span>Run picks most quota</button>
    {:else if open === "codex"}
    <button
      class="plain caption auto"
      class:on={codex.autoSwitch}
      role="switch"
      aria-checked={codex.autoSwitch}
      title="Switch Codex to the account with the most left when the active one runs low"
      disabled={!!store.busy}
      onclick={() => codex.setAutoSwitch(!codex.autoSwitch)}
    ><span class="track" aria-hidden="true"><span class="knob"></span></span>Auto-switch</button>
    {:else if isSwapProvider(open) && AUTO_SWAP_PROVIDERS.includes(open)}
    {@const on = feed.provider(open)?.autoSwitch?.on ?? false}
    {@const p = open}
    <button
      class="plain caption auto"
      class:on
      role="switch"
      aria-checked={on}
      title={autoHelp(providerName(open, feed.feed), feed.provider(open)?.autoSwitch?.threshold ?? SWAP_DEFAULT_THRESHOLD)}
      disabled={!!store.busy}
      onclick={() => swap.setAuto(p, { on: !on })}
    ><span class="track" aria-hidden="true"><span class="knob"></span></span>Auto-switch</button>
    {:else}
    <!-- No auto-switch: the switch keeps its room, so the header doesn't shift as rows open. -->
    <span class="caption auto placeholder" aria-hidden="true"><span class="track"><span class="knob"></span></span>Auto-switch</span>
    {/if}
    <span class="spacer"></span>
    <button class="plain" title={refreshing ? "Refreshing…" : "Refresh"} aria-label="Refresh" disabled={refreshing} onclick={refresh}><Icon name="refresh" size={14} spinning={refreshing} /></button>
    {#if addMenu[0]?.items.length}<MenuButton sections={addMenu} plain ariaLabel="Add an account" title="Add a {providerName(open, feed.feed)} account"><Icon name="plus" size={14} /></MenuButton>{/if}
    <!-- Beside refresh and add, so the footer's Switch has the room to name its account. -->
    <!-- macOS: click opens the dashboard, hold picks a section; here a split button with a chevron. -->
    <span class="split">
      <button class="plain" title="Open the dashboard" aria-label="Open the dashboard" onclick={() => api.openDashboard()}><Icon name="dashboard" size={14} /></button>
      <MenuButton sections={sectionMenu((id) => api.openDashboard(id))} plain ariaLabel="Open the dashboard at a section" title="Open the dashboard at a section"
        ><Icon name="chevronUp" size={10} /></MenuButton
      >
    </span>
    <MenuButton sections={moreMenu} plain ariaLabel="More" title="More"><Icon name="more" size={14} /></MenuButton>
  </header>

  <div class="hairline"></div>
  {#each rows as id (id)}
    {@render providerRow(id)}
    {#if id === open}
      <div class="body">
        {#if id === "claude"}
          {@render claudeBody()}
        {:else}
          <ProviderPanelBody {id} />
        {/if}
      </div>
    {/if}
  {/each}
  <!-- Below the provider rows, as on macOS: Second brain, once it is set up here. -->
  <BrainFlyoutRow />
  {#if store.update?.state.phase === "ready"}
    <div class="update caption">
      <span>HaryX {store.update.state.readyVersion} is ready</span>
      <button onclick={() => api.updateRestart().catch((e) => store.flash(String(e), true))}>Restart</button>
    </div>
  {:else if store.update?.state.phase === "downloading"}
    <p class="caption event">Downloading the HaryX update…</p>
  {:else if store.update?.available}
    <div class="update caption">
      <span>HaryX {store.update.available} is available</span>
      <span class="actions">
        <button onclick={() => api.openDashboard("about")}>Details</button>
        <button class="primary" onclick={() => api.updateDownload().catch((e) => store.flash(String(e), true))}>Install</button>
      </span>
    </div>
  {/if}
  {#if store.message}
    <div class="banner" class:error={store.message.error} role="status">{store.message.text}</div>
  {:else if store.busy}
    <div class="banner" role="status">{store.busy}…</div>
  {/if}

</main>

<style>
  /* One compact row per provider: 18px mascot, the provider, its account, tightest % and reset. */
  .provider-row {
    display: grid;
    grid-template-columns: 18px auto minmax(0, 1fr) 40px 70px;
    align-items: center;
    column-gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border-radius: var(--radius-control);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .provider-row:hover:not(.open) {
    background: color-mix(in srgb, var(--fill-strong) 50%, transparent);
  }
  .provider-row.open {
    background: var(--fill);
  }
  .provider-name {
    font-weight: 600;
  }
  .account {
    min-width: 0;
  }
  .clock-col {
    font-variant-numeric: tabular-nums;
  }
  .no-mascot {
    width: 18px;
    height: 18px;
  }
  /* The open row's body takes the room left; its own lists scroll inside it. */
  .body {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 8px 0 10px;
  }
  .flyout {
    height: 100%;
    overflow-y: auto;
    padding: 14px;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  header,
  footer,
  .row,
  .reading {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .running .dot {
    margin-right: 4px;
  }
  .auto {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--label-2);
    font-weight: 500;
  }
  .auto.on {
    color: var(--cyan-text);
  }
  .split {
    display: inline-flex;
    align-items: center;
  }
  .split :global(button) {
    padding-inline: 3px;
  }
  .auto.placeholder {
    visibility: hidden;
  }
  .track {
    width: 22px;
    height: 12px;
    padding: 1px;
    border-radius: 6px;
    background: var(--track);
    display: inline-flex;
  }
  .auto.on .track {
    background: var(--cyan-ink);
    justify-content: flex-end;
  }
  .knob {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: #fff;
  }
  .name {
    flex: 1;
    font-size: 13px;
  }
  .name .badge {
    margin-left: 6px;
  }
  .reading {
    align-items: baseline;
    margin: 6px 0 8px;
  }
  .figure {
    font-size: 12px;
  }
  .big {
    font-size: 44px;
  }
  .big.warn,
  .warn-text {
    color: var(--amber-text);
  }
  .big.limit,
  .limit-text {
    color: var(--red-text);
  }
  .clock {
    font-size: 18px;
    font-weight: 500;
    color: var(--label-2);
  }
  .pace,
  .week-line {
    margin-top: 6px;
    margin-bottom: 4px;
  }
  /* Room between the pace line and the other window's line, so they don't crowd. */
  .week-line {
    margin-top: 14px;
  }
  /* Hidden by opacity, so the column keeps its width and the button stays in the tab order. */
  .row-item .use {
    opacity: 0;
  }
  .row-item:hover .use,
  .row-item:focus-within .use {
    opacity: 1;
  }
  .note {
    margin-top: 8px;
    color: var(--amber-text);
  }
  .sign-in {
    margin-top: 8px;
    background: var(--amber);
  }
  .empty {
    margin: 8px 0;
  }
  .almanac {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .rows {
    overflow-y: auto;
    max-height: 300px;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 40px 40px 70px 52px;
    column-gap: 10px;
    align-items: center;
    padding: 5px 8px;
  }
  .row-item {
    border-radius: var(--radius-control);
  }
  .group-row {
    margin: 6px 8px 0;
    font-weight: 500;
  }
  .held-toggle {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 8px 0 2px;
    padding: 2px 8px;
    font-weight: 500;
  }
  .chevron {
    display: inline-flex;
    transition: transform 120ms ease-out;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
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
  .row-item.off {
    opacity: 0.5;
  }
  .num {
    text-align: right;
  }
  .update {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: 8px 0 0;
    font-weight: 600;
    color: var(--accent, inherit);
  }
  .update .actions {
    display: flex;
    gap: 6px;
  }
  .stuck-row {
    color: var(--amber-text);
  }
  .event {
    margin: 8px 0 0;
    color: var(--label-2);
  }
  .banner {
    margin-top: 8px;
  }
  footer {
    margin-top: 12px;
  }
  .switch {
    flex: 1;
    padding: 8px;
  }
  .split {
    position: relative;
    display: flex;
    gap: 1px;
  }
  .menu {
    position: absolute;
    right: 0;
    bottom: 110%;
    min-width: 220px;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--separator);
    border-radius: var(--radius-banner);
    padding: 4px;
    z-index: 2;
  }
  .menu button {
    text-align: left;
    background: transparent;
  }
  .menu button:hover:not(:disabled) {
    background: var(--fill);
  }
  .row-menu {
    position: static;
    margin: 2px 8px 6px 32px;
    min-width: 0;
  }
  .sep {
    height: 1px;
    margin: 3px 4px;
    background: var(--separator);
  }
  .menu-head {
    margin: 2px 8px;
  }
  .menu {
    max-height: 420px;
    overflow-y: auto;
  }
  button.identity {
    padding: 0;
    text-align: left;
    color: inherit;
    font: inherit;
  }
</style>
