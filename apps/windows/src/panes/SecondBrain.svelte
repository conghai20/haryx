<script lang="ts">
  // Second brain: an Obsidian vault kept in a private GitHub repository by the haryx CLI
  // (`haryx brain …`). Not set up: the setup steps. Set up: the reading (state, last and next
  // sync, what waits, Open in Obsidian), any conflicts or error, then the Sync, Connections, Vault, GitHub
  // sign-in and AI agents sections. Same layout, order and words as macOS.
  import { onMount } from "svelte";
  import { ask, open as openDialog } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { store } from "../lib/store.svelte";
  import { middleTruncate } from "../lib/text";
  import {
    agentsCaption,
    agentsTitle,
    authLabel,
    lfsText,
    obsidianButton,
    repoLabel,
    repoUrl,
    scheduleLine,
    skippedText,
    stateLabel,
    syncPhrase,
  } from "../lib/brain";
  import Setting from "../components/Setting.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";
  import BrainSetup from "../components/BrainSetup.svelte";
  import BrainNotices from "../components/BrainNotices.svelte";
  import BrainSignIn from "../components/BrainSignIn.svelte";
  import BrainConnections from "../components/BrainConnections.svelte";
  import SecondBrainWorkflows from "../components/SecondBrainWorkflows.svelte";

  /** The folder path's length before it is cut in the middle. */
  const PATH_CHARS = 48;

  onMount(() => brain.watch());

  let s = $derived(brain.status);
  let tone = $derived(s?.state === "synced" ? "live" : s?.state === "conflict" || s?.state === "error" ? "warn" : "");

  async function changeFolder() {
    try {
      const picked = await openDialog({ directory: true, multiple: false, title: "Choose an empty folder, or a copy of the vault" });
      if (typeof picked === "string") void brain.run("Moving the vault", { action: "move", path: picked });
    } catch (e) {
      brain.error = String(e);
    }
  }

  async function disconnect(folder: string | null) {
    const sure = await ask(
      `Background sync stops and your AI agents are unlinked. The notes stay in ${folder ?? "their folder"}; nothing changes on GitHub or on your other machines.`,
      { title: "Disconnect this PC from the second brain?", kind: "warning", okLabel: "Disconnect", cancelLabel: "Cancel" },
    );
    if (sure) void brain.run("Disconnecting", { action: "disconnect" });
  }

  function openRepo() {
    api.brainOpenRepo().catch((e) => (brain.error = String(e)));
  }
</script>

{#snippet head(id: string, title: string)}
  <div class="settings-head"><h2 {id}>{title}</h2></div>
{/snippet}

{#if !s}
  {#if brain.loadError}
    <div class="banner error" role="alert">{brain.loadError}</div>
  {:else}
    <p class="caption secondary" role="status">Loading the second brain…</p>
  {/if}
{:else if !s.configured}
  <BrainSetup status={s} />
{:else}
  <div class="head">
    <span class="badge {tone}">{stateLabel(s.state)}</span>
    <div class="reading" title={s.lastSyncAt ?? "No sync yet"}>
      <span>{syncPhrase(s, store.now)}</span>
      <span class="caption secondary">{scheduleLine(s, store.now)}</span>
    </div>
    <div class="open">
      <button class="primary" disabled={!!brain.busy} onclick={brain.open}>{obsidianButton(s.obsidian)}</button>
      {#if s.obsidian === "not-registered"}
        <span class="caption secondary hint">Obsidian doesn't know this vault yet: choose <strong>Open folder as vault</strong> and pick the folder.</span>
      {/if}
    </div>
  </div>

  <BrainNotices status={s} />

  <section class="settings-section" aria-labelledby="brain-sync">
    {@render head("brain-sync", "Sync")}
    <SettingSwitch
      label="Background sync"
      caption="Every 2 minutes, also when the app is closed."
      checked={s.schedule === "on"}
      disabled={!!brain.busy}
      onchange={(on) => on !== (s.schedule === "on") && brain.run(on ? "Turning on background sync" : "Turning off background sync", { action: "schedule", on })}
    />
    <div class="setting-actions">
      <!-- Pausing is a CLI matter (haryx brain pause); the switch above is the everyday control.
           A paused vault offers only the way back. -->
      {#if s.state === "paused"}
        <button disabled={!!brain.busy} onclick={() => brain.run("Resuming", { action: "resume" })}>Resume</button>
      {:else}
        <button disabled={!!brain.busy || s.state === "syncing"} onclick={brain.sync}>{brain.busy === "Syncing" ? "Syncing…" : "Sync now"}</button>
      {/if}
      {#if brain.busy && brain.busy !== "Syncing"}<span class="caption secondary" role="status">{brain.busy}…</span>{/if}
    </div>
    {#if brain.error}<div class="banner error inline-error" role="alert">{brain.error}</div>{/if}
  </section>

  <section class="settings-section" aria-labelledby="brain-connections">
    {@render head("brain-connections", "Connections")}
    <BrainConnections status={s} now={store.now} />
  </section>

  <section class="settings-section" aria-labelledby="brain-workflows">
    {@render head("brain-workflows", "Workflows")}
    <SecondBrainWorkflows />
  </section>

  <section class="settings-section" aria-labelledby="brain-vault">
    {@render head("brain-vault", "Vault")}
    <Setting label="Folder">
      <span class="mono" title={s.path}>{middleTruncate(s.path ?? "", PATH_CHARS)}</span>
      <button onclick={() => brain.reveal()}>Show folder</button>
    </Setting>
    <Setting label="Repository">
      {#if repoUrl(s.repo)}
        <button class="plain repo-link" title={repoUrl(s.repo)} onclick={openRepo}>{repoLabel(s.repo)}</button>
      {:else}
        <span class="mono" title={s.repo}>{middleTruncate(repoLabel(s.repo), PATH_CHARS)}</span>
      {/if}
    </Setting>
    <Setting label="Signed in through">
      <span class="secondary">{authLabel(s.auth)}</span>
    </Setting>
    {#if s.auth === "none" && s.error?.kind !== "auth"}<BrainSignIn />{/if}
    <Setting label="Attachments">
      <span class="secondary">{lfsText(s.lfsBytes)}</span>
    </Setting>
    <div class="setting-actions">
      <button disabled={!!brain.busy} onclick={changeFolder}>Change folder…</button>
      <span class="caption secondary">An empty folder, or a copy of this vault.</span>
      <button class="destructive push" disabled={!!brain.busy} onclick={() => disconnect(s.path)}>Disconnect this PC</button>
    </div>
  </section>

  <section class="settings-section" aria-labelledby="brain-agents">
    {@render head("brain-agents", "AI agents")}
    <SettingSwitch
      label="Link AI agents"
      caption={agentsCaption(s.agentsLinked)}
      title={agentsTitle(s.agentsLinked)}
      checked={s.agentsLinked.length > 0}
      disabled={!!brain.busy}
      onchange={(on) => on !== s.agentsLinked.length > 0 && brain.run(on ? "Linking AI agents" : "Unlinking AI agents", { action: "agents", on })}
    />
    {#each s.agentsSkipped as skipped (skipped.agent)}
      <p class="caption tertiary skipped">{skippedText(skipped)}</p>
    {/each}
  </section>
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 16px;
  }
  .reading {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .badge.warn {
    color: var(--amber-text);
    background: color-mix(in srgb, var(--amber) 18%, transparent);
  }
  .hint {
    max-width: 320px;
    text-align: right;
  }
  .open {
    margin-left: auto;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
  }
  .push {
    margin-left: auto;
  }
  .inline-error {
    margin-top: 12px;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .repo-link {
    font-family: var(--font-mono);
    font-size: 12px;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .skipped {
    margin: 0 0 6px;
  }
</style>
