<script lang="ts">
  // A Gemini, Antigravity, Codex (or any feed provider's) account card, laid out and sized as
  // Claude's AccountCard (macOS FeedAccountCard): mascot with its provider badge, name, badges (IN
  // USE, plan, OFF, AT LIMIT), the Display Card figure of the tightest window with its label, its
  // Tide Staff, the other window as the Week Staff line, a status line and the action row with the
  // "…" menu (also the right-click menu). The account in use is a card like the others. Every card
  // keeps the same rows whether usage is known or not, so a row of cards stays one height. The
  // `.hit` button under the content is the card's one control: it opens the details panel.
  import * as act from "../lib/accountActions";
  import { resetLabel } from "../lib/antigravity";
  import { hasUsage, providerName, secondWindow, tideWindow, tightestWindow, windowSeconds, type FeedAccount } from "../lib/feed";
  import { AT_LIMIT_HELP, atLimit, feedStatus, readingLabel, shortLabel } from "../lib/feedCard";
  import { antigravity } from "../lib/antigravity.svelte";
  import { codex } from "../lib/codex.svelte";
  import { feed } from "../lib/feed.svelte";
  import { store } from "../lib/store.svelte";
  import { HIGH_PCT, SEVEN_DAY_S, cardWeeklyPace, middleEllipsis, paceLine, pctLabel, tier } from "../lib/tide";
  import { resetsIn } from "../lib/codex";
  import { feedLimitNote, readingCue } from "../lib/limit";
  import CodexDialog from "./CodexDialog.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import Icon from "./Icon.svelte";
  import Mascot from "./Mascot.svelte";
  import MenuButton from "./MenuButton.svelte";
  import TideStaff from "./TideStaff.svelte";

  let {
    account: a,
    selected,
    onselect,
    onrename,
  }: { account: FeedAccount; selected: boolean; onselect: () => void; onrename: () => void } = $props();

  let lead = $derived(tightestWindow(a.windows) ?? a.windows[0] ?? null);
  let other = $derived(secondWindow(a.windows, lead));
  let leadW = $derived(tideWindow(lead));
  let leadS = $derived(windowSeconds(lead?.kind ?? "") ?? SEVEN_DAY_S);
  let otherW = $derived(tideWindow(other));
  let leadTier = $derived(tier(leadW, leadS, store.now));
  let pace = $derived(lead?.kind === "fiveHour" ? paceLine(leadW, store.now) : null);
  let weekPace = $derived(other?.kind === "sevenDay" ? cardWeeklyPace(otherW, store.now) : null);
  /** Antigravity has no account in use: with its auto mode on, the one `haryx ai run` starts as. */
  let next = $derived(a.provider === "antigravity" && antigravity.autoSwitch && a.num === antigravity.next);
  let switchLabel = $derived(act.switchLabel(a));
  let signIn = $derived(act.signInLabel(a));
  let limitNote = $derived(a.active ? null : feedLimitNote(a, store.now));
  let note = $derived(limitNote && !a.disabled && a.signedIn ? { text: limitNote, warn: false } : feedStatus(a, lead));
  let leadSpan = $derived(lead ? shortLabel(lead) : "Usage");
  let summary = $derived(readingLabel(a.label, providerName(a.provider, feed.feed), lead?.pct, lead ? shortLabel(lead) : null, a.active));

  let handingOff = $state(false);
  let pointer = $state<{ x: number; y: number } | null>(null);
  let codexAccount = $derived(a.provider === "codex" ? (codex.accounts.find((x) => x.num === a.num) ?? null) : null);
  let menu = $derived(act.cardMenu(a, { details: onselect, rename: onrename, handoff: () => (handingOff = true) }));

  function openMenu(e: MouseEvent) {
    e.preventDefault();
    pointer = { x: e.clientX, y: e.clientY };
  }

  const run = (task: Promise<unknown>) => void task.catch((e) => store.fail(e, "That didn't work"));
</script>

<article class="card" class:selected class:off={!a.signedIn || a.disabled} aria-label={summary} oncontextmenu={openMenu}>
  <button class="hit" aria-label="Show details: {summary}" onclick={onselect}></button>
  <div class="identity">
    <Mascot seed={act.seedOf(a)} mood={act.moodOf(a)} provider={a.provider} size={72} />
    <div class="who">
      <strong class="truncate" title={a.label}>{middleEllipsis(a.label, 24)}</strong>
      <span class="caption tertiary truncate" title={act.detailOf(a)}>#{a.num}{act.detailOf(a) ? ` · ${act.detailOf(a)}` : ""}</span>
      <div class="badges">
        {#if a.active}<span class="badge live">In use</span>{/if}
        {#if next}<span class="badge live" title="`haryx ai run` without an account starts as this one">Next run</span>{/if}
        {#if a.plan}<span class="badge">{a.plan}</span>{/if}
        {#if a.credential === "api_key"}<span class="badge credential">API key</span>{/if}
        {#if a.credential === "vertex"}<span class="badge credential">Vertex</span>{/if}
        {#if a.disabled}<span class="badge">Off</span>{/if}
        {#if atLimit(lead)}<span class="badge limit" title={AT_LIMIT_HELP}>At limit</span>{/if}
      </div>
    </div>
  </div>

  <div class="reading">
    {#if hasUsage(a.provider)}
    <div class="figure-row">
      <span class="display figure" class:warn={leadTier === "warn"} class:limit={leadTier === "limit"}>{pctLabel(lead?.pct)}</span>
      <span class="caption secondary span" title={lead?.label}>{leadSpan}{#if readingCue(lead?.pct, false)}<span class:warn-text={leadTier === "warn"} class:limit-text={leadTier === "limit"}>{" · "}{readingCue(lead?.pct, false)}</span>{/if}</span>
      {#if resetLabel(lead?.resetsAt ?? null)}<span class="caption secondary reset">resets {resetLabel(lead?.resetsAt ?? null)}</span>{/if}
    </div>
    <TideStaff window={leadW} windowS={leadS} now={store.now} height={5} label="{lead?.label ?? 'Usage'} usage" off={a.disabled} />
    <div class="caption line">
      {#if pace && pace.text !== "on pace"}<span class:warn-text={pace.warn}>{pace.text}</span>{:else}&nbsp;{/if}
    </div>
    <div class="caption line">
      {#if other}
        <span class:warn-text={(other.pct ?? 0) >= HIGH_PCT}>{other.label} {pctLabel(other.pct)}{#if readingCue(other.pct, false)}{" · "}{readingCue(other.pct, false)}{/if}</span>
        {#if resetsIn(other.resetsAt, store.now)}<span class="tertiary"> · resets {resetsIn(other.resetsAt, store.now)}</span>{/if}
      {:else}&nbsp;{/if}
    </div>
    <TideStaff window={otherW} windowS={windowSeconds(other?.kind ?? "") ?? SEVEN_DAY_S} now={store.now} height={3} label="{other?.label ?? 'Week'} usage" off={a.disabled} />
    {/if}
    <div class="caption line truncate" class:warn-text={weekPace?.warn} class:secondary={!weekPace?.warn}>{weekPace?.text ?? ""}&nbsp;</div>
    <div class="caption note truncate" class:secondary={!note?.warn} title={note?.text}>{note?.text ?? ""}&nbsp;</div>
  </div>

  <div class="actions">
    {#if !a.signedIn && signIn}
      <button class="mini sign-in" onclick={() => run(act.signIn(a))}>{signIn}</button>
    {:else if switchLabel && limitNote}
      <!-- Still switchable, but it has no headroom: never offered like the others. -->
      <button class="mini quiet" disabled={!!store.busy} title="{limitNote}: switching to it gives no headroom" onclick={() => run(act.switchTo(a))}>{switchLabel}</button>
    {:else if switchLabel}
      <button class="mini" disabled={!!store.busy} onclick={() => run(act.switchTo(a))}>{switchLabel}</button>
    {/if}
    {#if act.canRun(a)}<button class="mini" disabled={!a.signedIn} onclick={() => run(act.runInFolder(a))}>Run…</button>{/if}
    <span class="more">
      <MenuButton plain sections={menu} ariaLabel="More actions for {a.label}" title="More actions"><Icon name="more" size={14} /></MenuButton>
    </span>
  </div>
</article>

{#if pointer}
  <ContextMenu sections={menu} x={pointer.x} y={pointer.y} label="{a.label} actions" onclose={() => (pointer = null)} />
{/if}
{#if handingOff && codexAccount}
  <CodexDialog kind="handoff" account={codexAccount} onclose={() => (handingOff = false)} />
{/if}

<style>
  /* The same box as AccountCard: fill, padding, radius and rows. */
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
  .card.selected {
    --badge-ring: color-mix(in srgb, var(--bg), var(--cyan) 17%);
    background: var(--selected);
  }
  .card.off :global(canvas) {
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
  /* Clicks on the reading fall through to .hit; only the action row and tooltips take their own. */
  .identity,
  .reading {
    position: relative;
    pointer-events: none;
  }
  .badges [title] {
    pointer-events: auto;
  }
  .actions {
    position: relative;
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
  .badge.credential {
    color: var(--cyan-text);
    background: color-mix(in srgb, var(--cyan) 18%, transparent);
  }
  .badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
    min-height: 18px;
  }
  .figure-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 2px 0 4px;
    min-width: 0;
  }
  /* A model group's span may wrap to a second line rather than be cut. */
  .span {
    flex: 0 1 auto;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .reset {
    margin-left: auto;
    flex: none;
    white-space: nowrap;
  }
  .figure {
    font-size: 28px;
    flex: none;
  }
  .figure.warn,
  .warn-text {
    color: var(--amber-text);
  }
  .figure.limit,
  .limit-text {
    color: var(--red-text);
  }
  .mini.quiet {
    background: transparent;
    color: var(--label-2);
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
  .actions :global(button) {
    white-space: nowrap;
  }
  .more {
    margin-left: auto;
  }
  .sign-in {
    background: var(--amber);
    color: light-dark(white, #1c1c1c);
  }
</style>
