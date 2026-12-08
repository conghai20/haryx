<script lang="ts">
  // One account card, as macOS AccountCard / ActiveAccountCard. `live` is the account in use: a
  // wider card above the grid with a larger mascot and figure and the IN USE pill by its name. The
  // reading leads with the tightest window (the week once it is used more than the 5-hour), with
  // the other window under it. The `.hit` button under the content is the card's one control. An Off account (held out of rotation) steps back: a lighter fill, a pause
  // mark before its name, a dimmed mascot and Turn On in place of Switch. Its usage is still tracked,
  // so it keeps the full tide reading; "Off: out of rotation" takes the note line.
  import { actions } from "../lib/actions";
  import { accountGroups, groupLabel, groupsInUse } from "../lib/groups";
  import { desktopAction, desktopHelp, desktopTarget } from "../lib/desktop";
  import { exhausted } from "../lib/handoff";
  import { store } from "../lib/store.svelte";
  import { AT_LIMIT_HELP, OUT_OF_ROTATION, readingLabel } from "../lib/feedCard";
  import { FIVE_HOUR_S, HIGH_PCT, SETUP_TOKEN_TIP, SEVEN_DAY_S, cardWeeklyPace, credentialLabel, displayName, middleEllipsis, needsRelogin, paceLine, pctLabel, runOutLabel, statusNote, tier, weekIsTighter } from "../lib/tide";
  import { isShared, parseShared, sharedBadge } from "../lib/team";
  import { teams } from "../lib/team.svelte";
  import type { Account } from "../lib/types";
  import Mascot from "./Mascot.svelte";
  import TideStaff from "./TideStaff.svelte";
  import WeekTide from "./WeekTide.svelte";
  import Icon from "./Icon.svelte";
  import { claudeLimitNote, readingCue } from "../lib/limit";

  let {
    account: a,
    live = false,
    transitionName,
    selected,
    onselect,
    oncontextmenu,
    onsettoken,
  }: {
    account: Account;
    live?: boolean;
    /** Unique on the page: an account in two groups shows twice, and a repeated name stops the transition. */
    transitionName: string;
    selected: boolean;
    onselect: () => void;
    oncontextmenu: (e: MouseEvent) => void;
    /** Opens the setup-token dialog for this account, keeping its settings. */
    onsettoken: () => void;
  } = $props();

  let off = $derived(!!a.disabled);
  let five = $derived(a.usage?.fiveHour);
  let shared = $derived(parseShared(a.shared));
  let week = $derived(a.usage?.sevenDay);
  let weekLeads = $derived(weekIsTighter(a.usage));
  let lead = $derived(weekLeads ? week : five);
  let leadS = $derived(weekLeads ? SEVEN_DAY_S : FIVE_HOUR_S);
  let leadSpan = $derived(weekLeads ? "Week" : "5-hour");
  let leadClock = $derived(lead?.clock ?? (weekLeads && week?.resetsAt ? runOutLabel(week.resetsAt) : null));
  let leadTier = $derived(tier(lead, leadS, store.now));
  /** "near limit" / "at limit" by the figure, so the tier reads without colour (ahead of pace has its own line). */
  let leadCue = $derived(readingCue(lead?.pct, false));
  let other = $derived(weekLeads ? five : week);
  /** Only the 5-hour pace sits under the figure; the week's has its own line at the bottom. */
  let pace = $derived(weekLeads ? null : paceLine(five, store.now));
  let weekPace = $derived(cardWeeklyPace(week, store.now));
  let running = $derived(store.runningFor(a));
  let limitNote = $derived(off || a.active ? null : claudeLimitNote(a, store.now));
  let note = $derived(statusNote(a) ?? limitNote);
  let desktopTargetFor = $derived(desktopTarget(a.number, store.desktops));
  let desktop = $derived(store.prefs?.desktopPerAccount ? desktopAction(desktopTargetFor) : null);

  let summary = $derived(readingLabel(displayName(a), "Claude", lead?.pct, leadSpan, a.active));
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<article style:view-transition-name={transitionName} class="card" class:live class:off class:selected class:limit={!off && exhausted(a)} aria-label={summary} {oncontextmenu}>
  <button class="hit" aria-label="Show details: {summary}" onclick={onselect}></button>
  <div class="identity">
    <Mascot account={a} size={live ? 96 : 72} />
    <div class="who">
      <div class="name-row">
        {#if off}
          <svg class="pause" viewBox="0 0 16 16" role="img" aria-label="Off">
            <circle cx="8" cy="8" r="7" />
            <rect x="5.5" y="4.75" width="1.75" height="6.5" rx="0.5" />
            <rect x="8.75" y="4.75" width="1.75" height="6.5" rx="0.5" />
          </svg>
        {/if}
        <strong class="truncate" class:secondary={off} title={displayName(a)}>{middleEllipsis(displayName(a), live ? 40 : 24)}</strong>
        {#if live}<span class="badge live in-use">In use</span>{/if}
      </div>
      <span class="caption tertiary truncate">#{a.number} · {a.email}</span>
      <div class="badges">
        {#if a.plan?.label}<span class="badge">{a.plan.label}</span>{/if}
        {#if credentialLabel(a)}
          <span
            class="badge credential"
            title={a.credential === "setup_token" ? "Signs in with a claude setup-token token, valid for one year" : "Signs in with an API key"}
            >{credentialLabel(a)}</span
          >
        {/if}
        {#if shared}
          <span class="badge shared" title="{sharedBadge(shared)}. Only the team admin can change its token or email.">{sharedBadge(shared)}</span>
        {/if}
        {#if !off && exhausted(a)}<span class="badge limit" title={AT_LIMIT_HELP}>At limit</span>{/if}
        {#if running > 0}
          <span class="caption running"><span class="dot"></span> {running === 1 ? "running" : `${running} running`}</span>
        {/if}
      </div>
      {#if live && groupsInUse(store.accounts)}
        <!-- The grid's sections name a card's group, but the In use card sits above them. -->
        <div class="badges" title="Group: {groupLabel(a)}. Automatic switching picks from this group first" aria-label="Group: {groupLabel(a)}">
          {#each accountGroups(a).length > 0 ? accountGroups(a) : ["Ungrouped"] as name (name)}
            <span class="badge group">{name}</span>
          {/each}
        </div>
      {/if}
      {#if live}
        <div class="actions">
          {#if needsRelogin(a) && !isShared(a)}
            <button class="mini sign-in" onclick={() => actions.signIn(a)}>Sign in again</button>
            <button class="mini" title={SETUP_TOKEN_TIP} onclick={onsettoken}>Set setup token</button>
          {/if}
          {#if desktop}<button class="mini" title={desktopHelp(desktopTargetFor, a.email)} onclick={() => actions.openDesktop(a)}>{desktop}</button>{/if}
          {#if teams.offersShare(a)}<button class="mini" onclick={() => (teams.shareRequest = a)}>Share…</button>{/if}
          <button class="mini icon" title="Run Claude as this account in a new terminal" aria-label="Run Claude as this account" onclick={() => actions.runAs(a)}><Icon name="terminal" /></button>
        </div>
      {/if}
    </div>
  </div>

  <div class="reading">
    <div class="figure-row">
      <span class="display figure" class:warn={leadTier === "warn"} class:limit={leadTier === "limit"}>{pctLabel(lead?.pct)}</span>
      <span class="caption secondary">{leadSpan}{#if leadCue}<span class:warn-text={leadTier === "warn"} class:limit-text={leadTier === "limit"}>{" · "}{leadCue}</span>{/if}</span>
      {#if leadClock}<span class="caption secondary reset">resets {leadClock}</span>{/if}
    </div>
    <TideStaff window={lead} windowS={leadS} now={store.now} height={5} label="{leadSpan} usage" {off} />
    <div class="caption line">
      {#if pace && pace.text !== "on pace"}<span class:warn-text={pace.warn}>{pace.text}</span>{:else}&nbsp;{/if}
    </div>
    <div class="caption line">
      <span class:warn-text={(other?.pct ?? 0) >= HIGH_PCT}>{weekLeads ? "5-hour" : "Week"} {pctLabel(other?.pct)}{#if readingCue(other?.pct, false)}{" · "}{readingCue(other?.pct, false)}{/if}</span>
      {#if other?.countdown}<span class="tertiary"> · resets in {other.countdown}</span>{/if}
    </div>
    {#if weekLeads}
      <div class="week-tide"><TideStaff window={five} windowS={FIVE_HOUR_S} now={store.now} height={3} label="5-hour usage" {off} /></div>
    {:else}
      <div class="week-tide"><WeekTide window={week} readings={store.weekReadings[a.number] ?? []} now={store.now} {off} /></div>
    {/if}
    <div class="caption line truncate" class:warn-text={weekPace?.warn} class:secondary={!weekPace?.warn} aria-label={weekPace ? `Weekly pace: ${weekPace.text}` : undefined}>
      {weekPace?.text ?? ""}&nbsp;
    </div>
    <div class="caption note" class:secondary={!note}>{note ?? (off ? OUT_OF_ROTATION : "")}&nbsp;</div>
  </div>

  {#if !live}
    <div class="actions">
      <!-- One titled action, the rest icon-only with tooltips (macOS AccountCard). -->
      {#if needsRelogin(a) && !isShared(a)}
        <button class="mini sign-in" onclick={() => actions.signIn(a)}>Sign in again</button>
        <button class="mini icon" title={SETUP_TOKEN_TIP} aria-label="Set setup token" onclick={onsettoken}><Icon name="key" /></button>
      {:else if off}
        <button class="mini" title="Put this account back in rotation" disabled={!!store.busy} onclick={() => actions.setDisabled(a, false)}>Turn on</button>
      {:else if limitNote}
        <!-- Still switchable, but never offered as if it would help: it has no headroom. -->
        <button class="mini quiet" disabled={!!store.busy} title="{limitNote}: switching to it gives no headroom" onclick={() => actions.use(a)}>Switch</button>
      {:else}
        <button class="mini" disabled={!!store.busy} onclick={() => actions.use(a)}>Switch</button>
      {/if}
      <span class="spacer"></span>
      {#if teams.offersShare(a)}<button class="mini icon" title="Share this account with your team" aria-label="Share with team" onclick={() => (teams.shareRequest = a)}><Icon name="team" /></button>{/if}
      {#if desktop}<button class="mini icon" title={desktopHelp(desktopTargetFor, a.email)} aria-label={desktop} onclick={() => actions.openDesktop(a)}><Icon name="window" /></button>{/if}
      <button class="mini icon" title="Run Claude as this account in a new terminal" aria-label="Run Claude as this account" onclick={() => actions.runAs(a)}><Icon name="terminal" /></button>
    </div>
  {/if}
</article>

<style>
  .badge.shared {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .week-tide {
    margin-top: 2px;
  }
  .card {
    --badge-ring: var(--surface-card);
    position: relative;
    padding: 14px;
    border-radius: var(--radius-card);
    background: var(--fill);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .card.off {
    background: color-mix(in srgb, var(--fill) 55%, transparent);
  }
  .card.selected {
    --badge-ring: color-mix(in srgb, var(--bg), var(--cyan) 17%);
    background: var(--selected);
  }
  /* The live card: identity left, the reading right; stacked when the card is too narrow for both,
     as macOS's ViewThatFits. Wrapping follows the card's own width, not the window's, so opening
     the details panel stacks it too. */
  .card.live {
    grid-column: 1 / -1;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 14px 24px;
    padding: 18px;
  }
  .card.live > .identity {
    flex: 1 1 260px;
    max-width: 420px;
    min-width: 0;
  }
  .card.live > .reading {
    flex: 999 1 280px;
    min-width: 0;
  }
  .card.off :global(canvas),
  .card.limit :global(canvas) {
    opacity: 0.55;
  }
  .hit {
    position: absolute;
    inset: 0;
    background: transparent;
    border-radius: var(--radius-card);
    padding: 0;
  }
  .hit:hover {
    background: transparent;
  }
  .identity,
  .reading,
  .actions {
    position: relative;
  }
  /* Clicks on the content fall through to .hit; controls and tooltips keep their own. */
  .identity,
  .reading {
    pointer-events: none;
  }
  .identity button,
  .badges [title] {
    pointer-events: auto;
  }
  .identity {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }
  .who {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: 13px;
  }
  .live .who strong {
    font-size: 16px;
  }
  .name-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .pause {
    flex: none;
    width: 14px;
    height: 14px;
  }
  .pause circle {
    fill: var(--label-2);
  }
  .pause rect {
    fill: var(--surface);
  }
  .in-use {
    flex: none;
  }
  /* Tinted like macOS's credential chip, apart from the grey plan badges. */
  .badge.credential {
    color: var(--cyan-text);
    background: color-mix(in srgb, var(--cyan) 18%, transparent);
  }
  /* A group keeps the spelling it was given, as macOS's group chip does. */
  .badge.group {
    text-transform: none;
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
  }
  .running .dot {
    margin-right: 3px;
  }
  .figure-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 2px 0 4px;
  }
  .reset {
    margin-left: auto;
  }
  .figure {
    font-size: 28px;
  }
  .live .figure {
    font-size: 44px;
  }
  .figure.warn,
  .warn-text {
    color: var(--amber-text);
  }
  .figure.limit,
  .limit-text {
    color: var(--red-text);
  }
  .line {
    margin-top: 4px;
    min-height: 14px;
  }
  .note {
    color: var(--amber-text);
    margin-top: 6px;
    min-height: 14px;
  }
  .note.secondary {
    color: var(--label-2);
  }
  .actions {
    margin-top: auto;
    padding-top: 6px;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .mini.icon {
    padding-inline: 6px;
    display: inline-grid;
    place-items: center;
  }
  /* An account at its limit: Switch stays, but steps back from the other cards' Switch. */
  .mini.quiet {
    background: transparent;
    color: var(--label-2);
  }
  /* Dark text on the dark theme's bright amber: white there was about 2:1. */
  .sign-in {
    background: var(--amber);
    color: light-dark(white, #1c1c1c);
  }
</style>
