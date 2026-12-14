<script lang="ts">
  // Second brain: an Obsidian vault kept in a private GitHub repository by the haryx CLI
  // (`haryx brain …`). Not set up: the setup form. Set up: the state and Open in Obsidian, any
  // conflicts or error, then Folder, Repository, Last sync, Sign-in, Attachments, Background sync
  // and Link AI agents, and Sync now / Pause. Same layout, order and words as macOS.
  import { onMount } from "svelte";
  import { brain } from "../lib/brain.svelte";
  import { store } from "../lib/store.svelte";
  import { middleTruncate } from "../lib/text";
  import {
    aheadBehindText,
    agentsCaption,
    authLabel,
    lastSyncText,
    lfsText,
    obsidianButton,
    repoLabel,
    stateLabel,
  } from "../lib/brain";
  import Setting from "../components/Setting.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";
  import BrainSetup from "../components/BrainSetup.svelte";
  import BrainNotices from "../components/BrainNotices.svelte";
  import BrainSignIn from "../components/BrainSignIn.svelte";

  /** The folder path's length before it is cut in the middle. */
  const PATH_CHARS = 48;

  onMount(() => brain.watch());

  let s = $derived(brain.status);
  let tone = $derived(s?.state === "synced" ? "live" : s?.state === "conflict" || s?.state === "error" ? "warn" : "");
</script>

{#if !s}
  {#if brain.loadError}
    <div class="banner error" role="alert">{brain.loadError}</div>
  {:else}
    <p class="caption secondary" role="status">Loading the second brain…</p>
  {/if}
{:else if !s.configured}
  <BrainSetup status={s} />
{:else}
  {@const waiting = aheadBehindText(s)}
  <div class="head">
    <span class="badge {tone}">{stateLabel(s.state)}</span>
    {#if brain.busy}<span class="caption secondary" role="status">{brain.busy}…</span>{/if}
    {#if s.obsidian === "not-registered"}
      <span class="caption secondary hint">Obsidian doesn't know this vault yet: choose <strong>Open folder as vault</strong> and pick the folder.</span>
    {/if}
    <button class="primary open" disabled={!!brain.busy} onclick={brain.open}>{obsidianButton(s.obsidian)}</button>
  </div>

  <BrainNotices status={s} />

  <section class="settings-section" aria-label="Second brain">
    <Setting label="Folder">
      <span class="mono" title={s.path}>{middleTruncate(s.path ?? "", PATH_CHARS)}</span>
      <button onclick={() => brain.reveal()}>Show folder</button>
    </Setting>
    <Setting label="Repository">
      <span class="mono" title={s.repo}>{repoLabel(s.repo)}</span>
    </Setting>
    <Setting label="Last sync" caption={waiting}>
      <span>{lastSyncText(s.lastSyncAt, store.now)}</span>
    </Setting>
    <Setting label="Sign-in">
      <span>{authLabel(s.auth)}</span>
    </Setting>
    {#if s.auth === "none" && s.error?.kind !== "auth"}<BrainSignIn />{/if}
    <Setting label="Attachments">
      <span>{lfsText(s.lfsBytes)}</span>
    </Setting>
    <SettingSwitch
      label="Background sync"
      caption="Every 2 minutes, also when the app is closed."
      checked={s.schedule === "on"}
      disabled={!!brain.busy}
      onchange={(on) => brain.run(on ? "Turning on background sync" : "Turning off background sync", { action: "schedule", on })}
    />
    <SettingSwitch
      label="Link AI agents"
      caption={agentsCaption(s.agentsLinked)}
      checked={s.agentsLinked.length > 0}
      disabled={!!brain.busy}
      onchange={(on) => brain.run(on ? "Linking AI agents" : "Unlinking AI agents", { action: "agents", on })}
    />
    {#each s.agentsSkipped as skipped (skipped.agent)}
      <p class="caption tertiary skipped">{skipped.agent}: {skipped.reason}</p>
    {/each}
    <div class="setting-actions">
      <button disabled={!!brain.busy || s.state === "syncing"} onclick={brain.sync}>Sync now</button>
      {#if s.state === "paused"}
        <button disabled={!!brain.busy} onclick={() => brain.run("Resuming", { action: "resume" })}>Resume</button>
      {:else}
        <button disabled={!!brain.busy} onclick={() => brain.run("Pausing", { action: "pause" })}>Pause</button>
      {/if}
    </div>
    {#if brain.error}<div class="banner error inline-error" role="alert">{brain.error}</div>{/if}
  </section>
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 12px;
  }
  .badge.warn {
    color: var(--amber-text);
    background: color-mix(in srgb, var(--amber) 18%, transparent);
  }
  .open {
    margin-left: auto;
  }
  .hint {
    margin-left: auto;
    text-align: right;
  }
  .hint + .open {
    margin-left: 0;
  }
  .inline-error {
    margin-top: 12px;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .skipped {
    margin: 0 0 6px;
  }
</style>
