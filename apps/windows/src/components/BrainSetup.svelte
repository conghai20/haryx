<script lang="ts">
  // Second brain, not set up on this PC: a repository (or the one another machine synced here), a
  // folder chosen with the picker (never pre-filled), and Set up, disabled until both are there.
  import { open } from "@tauri-apps/plugin-dialog";
  import { brain } from "../lib/brain.svelte";
  import { BRAIN_TAGLINE, canSetUp, repoLabel, type BrainStatus } from "../lib/brain";
  import Setting from "./Setting.svelte";
  import BrainSignIn from "./BrainSignIn.svelte";

  let { status }: { status: BrainStatus } = $props();

  let repo = $state("");
  let folder = $state("");
  let running = $derived(brain.busy === "Setting up");

  async function choose() {
    try {
      const picked = await open({ directory: true, multiple: false, title: "Choose the vault folder" });
      if (typeof picked === "string") folder = picked;
    } catch (e) {
      brain.error = String(e);
    }
  }

  function setUp() {
    void brain.run("Setting up", { action: "init", path: folder, repo: status.repo ? null : repo.trim() });
  }
</script>

<section class="settings-section" aria-labelledby="brain-setup">
  <p class="secondary tagline">{BRAIN_TAGLINE}</p>
  <div class="settings-head">
    {#if status.repo}
      <h2 id="brain-setup">Set up from <code>{repoLabel(status.repo)}</code></h2>
    {:else}
      <h2 id="brain-setup">Set up</h2>
    {/if}
  </div>
  {#if !status.repo}
    <Setting label="Repository" caption="A private GitHub repository for the vault." for="brain-repo">
      <input id="brain-repo" bind:value={repo} placeholder="owner/name" spellcheck="false" autocomplete="off" />
    </Setting>
  {/if}
  <Setting label="Folder" caption="Where the vault lives on this PC." for="brain-folder">
    <input id="brain-folder" class="path" value={folder} readonly title={folder} />
    <button onclick={choose}>Choose folder…</button>
  </Setting>
  <div class="setting-actions">
    <button class="primary" disabled={!canSetUp(folder, repo, status.repo) || !!brain.busy} onclick={setUp}>
      {running ? "Setting up…" : "Set up"}
    </button>
    {#if brain.busy && !running}<span class="caption secondary" role="status">{brain.busy}…</span>{/if}
  </div>
  {#if brain.error}<p class="caption error-text" role="alert">{brain.error}</p>{/if}
  {#if status.auth === "none"}<BrainSignIn />{/if}
</section>

<style>
  .tagline {
    margin: 0 0 16px;
  }
  code,
  .path {
    font-family: var(--font-mono);
  }
  .path {
    width: 280px;
  }
  .error-text {
    margin: 0;
    color: var(--red-text);
  }
</style>
