<script lang="ts">
  // `haryx ai wake`: the background check (a scheduled task), quiet hours and weekly cap, a
  // per-account opt-in, and the recent wake events. Every change saves at once and reloads
  // `ai wake status --json`.
  import { onMount } from "svelte";
  import { feed } from "../lib/feed.svelte";
  import { WAKE_CAP_RULE, rangeText } from "../lib/threshold";
  import Setting from "../components/Setting.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";
  import ThresholdPreview from "../components/ThresholdPreview.svelte";
  import ThresholdStepper from "../components/ThresholdStepper.svelte";
  import { store } from "../lib/store.svelte";
  import { relativeTime, wakeFailedSignedOut, wakeResultText, wakeStatusLine } from "../lib/text";
  import { canRelogin, displayName, needsRelogin } from "../lib/tide";
  import { actions } from "../lib/actions";
  import { isShared } from "../lib/team";
  import type { WakeAccount, WakeStatus } from "../lib/types";

  const EVENTS_SHOWN = 20;
  const QUIET_RE = /^(\d{1,2}:\d{2})-(\d{1,2}:\d{2})$/;

  let wake = $derived(store.wake);
  let loadError = $derived(store.wakeError);
  let quietOn = $state(false);
  let quietStart = $state("01:00");
  let quietEnd = $state("06:00");
  let cap = $state(90);

  /** Claude's account in use and its week, for the cap's preview. */
  let claudeInUse = $derived(feed.inUse("claude"));
  let weekReading = $derived(claudeInUse?.windows.find((w) => w.kind === "sevenDay")?.pct ?? null);
  let onCount = $derived(wake?.accounts.filter((a) => a.on).length ?? 0);
  let allOn = $derived(!!wake && wake.accounts.length > 0 && onCount === wake.accounts.length);
  /** Some but not all on: the All accounts box shows a mixed state. */
  let someOn = $derived(onCount > 0 && !allOn);
  let events = $derived([...(wake?.events ?? [])].sort((a, b) => b.at - a.at).slice(0, EVENTS_SHOWN));

  const load = () => store.loadWake();

  /** The settings form follows each read of the stored wake settings. */
  function fillForm(w: WakeStatus) {
    cap = Math.round(w.weeklyCapPct);
    const m = w.quietHours ? QUIET_RE.exec(w.quietHours) : null;
    quietOn = !!m;
    if (m) {
      quietStart = (m[1] ?? "01:00").padStart(5, "0");
      quietEnd = (m[2] ?? "06:00").padStart(5, "0");
    }
  }
  $effect(() => {
    if (wake) fillForm(wake);
  });

  async function change(label: string, args: string[], success?: string) {
    await store.run(label, ["ai", "wake", ...args], { success });
    await load();
  }

  const setOn = (ref: string, on: boolean) => store.setWake(ref, on);
  const setTask = (install: boolean) => store.setWakeTask(install);
  /** Saves quiet hours and the weekly cap as soon as either changes; nothing when they match what is stored. */
  function saveSettings() {
    if (!wake || (quietOn && (!quietStart || !quietEnd))) return;
    const quiet = quietOn ? `${quietStart}-${quietEnd}` : null;
    if (quiet === (wake.quietHours ?? null) && cap === Math.round(wake.weeklyCapPct)) return;
    void change(
      "Saving wake settings",
      ["config", ...(quiet ? ["--quiet", quiet] : ["--no-quiet"]), "--weekly-cap", String(cap)],
      "Wake settings saved",
    );
  }

  function nameOf(row: WakeAccount): string {
    const a = store.accounts.find((x) => x.number === row.number);
    return a ? displayName(a) : row.alias || row.email;
  }

  function eventName(ref: string | null | undefined): string {
    const row = wake?.accounts.find((a) => String(a.number) === ref);
    return row ? nameOf(row) : ref ? `Account ${ref}` : "—";
  }

  const time = (iso: string | null | undefined) => (iso ? new Date(iso).getTime() : NaN);

  function when(iso: string | null | undefined): string {
    const t = time(iso);
    // "1 Dec, 14:05": the month in words, never an all-number date that reads differently by region.
    return Number.isNaN(t)
      ? "—"
      : new Date(t).toLocaleString(undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
  }

  /** "Woke 2 hr ago · next in 34 min", relative; the result follows it. */
  const statusLine = (row: WakeAccount) => wakeStatusLine(row, store.now);

  const absoluteLine = (row: WakeAccount) => `Last wake ${when(row.lastWakeAt)} · Next due ${when(row.nextDue)}`;

  /** The All accounts box: mixed when some are on. One click sends a single `wake on|off all`: on from
      off or mixed (as macOS), off when all are on. */
  function mixed(node: HTMLInputElement, value: boolean) {
    node.indeterminate = value;
    return { update: (v: boolean) => (node.indeterminate = v) };
  }

  onMount(load);
</script>

{#if wake}
  <section class="settings-section" aria-label="Background check">
    <SettingSwitch
      label="Background check"
      caption={wake.agentInstalled ? "On, checks every minute, even while HaryX is closed." : "Off. Opted-in accounts are not checked."}
      checked={wake.agentInstalled}
      disabled={!!store.busy}
      onchange={(on) => on !== wake?.agentInstalled && setTask(on)}
    />
    <p class="settings-note">
      When an opted-in account's 5-hour window resets, it sends one 1-token request to start the next window. Checks
      with nothing due read local files only.
    </p>
  </section>

  <section class="settings-section" aria-labelledby="wake-settings">
    <div class="settings-head"><h2 id="wake-settings">Settings</h2></div>
    <SettingSwitch
      label="Quiet hours"
      caption="No wakes between these times."
      checked={quietOn}
      disabled={!!store.busy}
      onchange={(on) => {
        quietOn = on;
        saveSettings();
      }}
    />
    {#if quietOn}
      <Setting label="From" for="quiet-from" indent>
        <input id="quiet-from" type="time" bind:value={quietStart} required onchange={saveSettings} />
      </Setting>
      <Setting label="Until" for="quiet-until" indent>
        <input id="quiet-until" type="time" bind:value={quietEnd} required onchange={saveSettings} />
      </Setting>
    {/if}
    <Setting label="Skip at weekly use" caption="No wake for an account whose week is past this. {rangeText(WAKE_CAP_RULE)}." for="cap">
      <ThresholdStepper
        id="cap"
        value={cap}
        rule={WAKE_CAP_RULE}
        label="Skip at weekly use"
        disabled={!!store.busy}
        onchange={(pct) => {
          cap = pct;
          saveSettings();
        }}
      />
    </Setting>
    <ThresholdPreview pct={weekReading} account={claudeInUse?.label ?? null} line={cap} verb="skips" />
  </section>

  <section class="settings-section" aria-labelledby="wake-accounts">
    <div class="settings-head"><h2 id="wake-accounts">Accounts</h2></div>
    {#if wake.accounts.length === 0}
      <p class="secondary">No accounts yet.</p>
    {:else}
      <ul class="accounts">
        <li class="all">
          <div class="who">
            <label for="wake-all"><strong>All accounts</strong></label>
            <span class="caption">{onCount} of {wake.accounts.length} on</span>
          </div>
          <input
            id="wake-all"
            type="checkbox"
            role="switch"
            class="switch"
            checked={allOn}
            use:mixed={someOn}
            aria-checked={someOn ? "mixed" : allOn}
            disabled={!!store.busy}
            onchange={() => setOn("all", !allOn)}
          />
        </li>
        {#each wake.accounts as row (row.number)}
          {@const failed = row.lastResult?.startsWith("failed") ?? false}
          {@const acct = store.accounts.find((a) => a.number === row.number)}
          <li>
            <div class="who" title={absoluteLine(row)}>
              <label for="wake-{row.number}" class="truncate">{nameOf(row)}</label>
              <span class="caption">
                {statusLine(row)}{#if row.lastResult}{" · "}<span class:fail={failed}>{wakeResultText(row.lastResult)}</span>{/if}
              </span>
            </div>
            {#if acct && canRelogin(acct) && !isShared(acct) && (needsRelogin(acct) || wakeFailedSignedOut(row.lastResult))}
              <!-- The wake failed signed out: the fix, here. -->
              <button class="mini" onclick={() => actions.signIn(acct)}>Sign in again</button>
            {/if}
            <input
              id="wake-{row.number}"
              type="checkbox"
              role="switch"
              class="switch"
              checked={row.on}
              disabled={!!store.busy}
              aria-label="Wake {nameOf(row)}"
              onchange={(e) => setOn(String(row.number), e.currentTarget.checked)}
            />
          </li>
        {/each}
      </ul>
      {#if onCount > 0 && !wake.agentInstalled}
        <p class="caption">The background check is off, so opted-in accounts are not checked. Turn it on above.</p>
      {/if}
    {/if}
  </section>

  <section class="settings-section" aria-labelledby="wake-events">
    <div class="settings-head"><h2 id="wake-events">Recent events</h2></div>
    {#if events.length === 0}
      <p class="secondary">No wakes yet.</p>
    {:else}
      <ul class="events">
        {#each events as ev, i (`${ev.at}-${i}`)}
          {@const at = ev.at * 1000}
          <li>
            <span class="tertiary" title={when(new Date(at).toISOString())}>{relativeTime(at, store.now)}</span>
            <span class="truncate">{eventName(ev.account)}</span>
            <span class:secondary={!ev.result.startsWith("failed")} class:fail={ev.result.startsWith("failed")}
              >{wakeResultText(ev.result)}</span
            >
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{:else if loadError}
  <div class="banner error" role="alert" title={loadError.detail}>
    {loadError.text} If this haryx has no wake command, upgrade it in Backup & maintenance.
  </div>
  <p><button onclick={load}>Try again</button></p>
{:else}
  <p class="secondary" role="status">Loading wake status…</p>
{/if}

<style>
  section p {
    margin: 4px 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .accounts li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 0;
    border-top: 1px solid var(--separator);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .fail {
    color: var(--red-text);
  }
  .events li {
    display: grid;
    grid-template-columns: 110px 1fr auto;
    gap: 10px;
    padding: 5px 0;
    border-top: 1px solid var(--separator);
  }
</style>
