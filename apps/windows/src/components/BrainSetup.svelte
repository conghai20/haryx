<script lang="ts">
  // Second brain, not set up on this PC: three steps in the order they are needed (GitHub sign-in,
  // the repository, the folder), then Set up, disabled with its reason until all three are done.
  // The folder is always the user's choice: never suggested or pre-filled. Same steps and words as
  // macOS.
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { BRAIN_GUIDE_URL, BRAIN_TAGLINE, authLabel, repoLabel, repoShapeOk, setupMissing, setupSteps, type BrainStatus } from "../lib/brain";
  import Setting from "./Setting.svelte";
  import BrainSignIn from "./BrainSignIn.svelte";
  import Icon from "./Icon.svelte";

  let { status }: { status: BrainStatus } = $props();

  let repo = $state("");
  let folder = $state("");
  let running = $derived(brain.busy === "Setting up");
  let steps = $derived(setupSteps(status.auth, status.repo, repo, folder));
  let missing = $derived(setupMissing(steps));
  /** Typed, but not as owner/name or a URL. */
  let misshaped = $derived(repo.trim() !== "" && !repoShapeOk(repo));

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

  function createRepo() {
    api.openLink("https://github.com/new").catch((e) => (brain.error = String(e)));
  }
</script>

{#snippet head(id: string, title: string, done: boolean)}
  <div class="settings-head">
    <h2 {id}>
      {title}
      {#if done}<span class="done" role="img" aria-label="Done"><Icon name="check" size={13} /></span>{/if}
    </h2>
  </div>
{/snippet}

<p class="secondary tagline">
  {BRAIN_TAGLINE}
  <button class="plain guide-link" onclick={() => api.openLink(BRAIN_GUIDE_URL).catch((e) => (brain.error = String(e)))}>How it works</button>
</p>

<section class="settings-section" aria-labelledby="brain-step-signin">
  {@render head("brain-step-signin", "GitHub sign-in", steps.signedIn)}
  {#if steps.signedIn}
    <Setting label="Signed in through"><span class="secondary">{authLabel(status.auth)}</span></Setting>
  {:else}
    <BrainSignIn />
  {/if}
</section>

<section class="settings-section" aria-labelledby="brain-step-repo">
  {@render head("brain-step-repo", "Repository", steps.repo)}
  {#if status.repo}
    <Setting label="Private repository" caption="From your other machines.">
      <span class="mono">{repoLabel(status.repo)}</span>
    </Setting>
  {:else}
    <Setting
      label="Private repository"
      caption={misshaped ? "Use owner/name, for example you/second-brain." : "Created empty on GitHub first."}
      for="brain-repo"
    >
      <input id="brain-repo" bind:value={repo} placeholder="owner/name" spellcheck="false" autocomplete="off" />
      <button onclick={createRepo}>Create on GitHub</button>
    </Setting>
  {/if}
</section>

<section class="settings-section" aria-labelledby="brain-step-folder">
  {@render head("brain-step-folder", "Folder", steps.folder)}
  <Setting label="Vault folder" caption="A folder of notes is pushed as it is; an empty folder gets the repository's notes.">
    <span class="path truncate" class:tertiary={!folder} title={folder}>{folder || "No folder chosen"}</span>
    <button onclick={choose}>Choose folder…</button>
  </Setting>
</section>

<section class="settings-section" aria-label="Set up">
  <div class="setting-actions">
    <button class="primary" disabled={!!missing || !!brain.busy} onclick={setUp}>
      {running ? "Setting up…" : "Set up"}
    </button>
    {#if missing && !brain.busy}<span class="caption secondary">{missing}</span>{/if}
    {#if brain.busy && !running}<span class="caption secondary" role="status">{brain.busy}…</span>{/if}
  </div>
  {#if brain.error}<p class="caption error-text" role="alert">{brain.error}</p>{/if}
</section>

<style>
  .tagline {
    margin: 0 0 16px;
  }
  .guide-link {
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  h2 {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .done {
    display: inline-flex;
    color: var(--label-2);
  }
  #brain-repo {
    width: 240px;
  }
  .mono {
    font-family: var(--font-mono);
  }
  .path {
    max-width: 360px;
  }
  .error-text {
    margin: 0;
    color: var(--red-text);
  }
</style>
