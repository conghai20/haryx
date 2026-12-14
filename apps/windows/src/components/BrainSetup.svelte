<script lang="ts">
  // Second brain, not set up on this PC: three steps in the order they are needed (GitHub sign-in,
  // the repository, the folder), then Set up, disabled with its reason until all three are done.
  // The folder is always the user's choice: never suggested or pre-filled. The sign-in is picked from
  // the ones this PC has, and the repository from the private ones it reaches (or typed). Same steps
  // and words as macOS.
  import { untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { brain } from "../lib/brain.svelte";
  import { BRAIN_GUIDE_URL, BRAIN_TAGLINE, authLabel, repoLabel, repoShapeOk, setupMissing, setupSteps, signInLabel, signInProblem, type BrainStatus, type SignInWay } from "../lib/brain";
  import Setting from "./Setting.svelte";
  import BrainSignIn from "./BrainSignIn.svelte";
  import Icon from "./Icon.svelte";

  let { status }: { status: BrainStatus } = $props();

  let repo = $state("");
  let folder = $state("");
  let running = $derived(brain.busy === "Setting up");
  let steps = $derived(setupSteps(status.auth, status.repo, repo, folder));
  let missing = $derived(setupMissing(steps));
  let ways = $derived(brain.signIns?.ways.filter((w) => w.available) ?? []);
  let current = $derived(ways.find((w) => w.way === status.auth));
  let problem = $derived(brain.signIns ? signInProblem(brain.signIns, status.auth) : null);
  let otherAccount = $state(false);

  // Read again whenever the sign-in in use changes.
  $effect(() => {
    void status.auth;
    untrack(() => void brain.loadChoices());
  });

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
    <Setting label="Signed in through" caption={problem ?? undefined} for={ways.length > 1 ? "brain-signin" : undefined}>
      {#if ways.length > 1}
        <select
          id="brain-signin"
          value={status.auth}
          disabled={!!brain.busy}
          onchange={(e) => void brain.chooseSignIn(e.currentTarget.value as SignInWay)}
        >
          {#each ways as w (w.way)}<option value={w.way}>{signInLabel(w)}</option>{/each}
        </select>
      {:else}
        <span class="secondary">{current ? signInLabel(current) : authLabel(status.auth)}</span>
      {/if}
    </Setting>
    <button class="plain other-account" aria-expanded={otherAccount} onclick={() => (otherAccount = !otherAccount)}>
      Use another GitHub account
    </button>
    {#if otherAccount}<BrainSignIn />{/if}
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
      {#if brain.repos?.length}
        <select
          aria-label="Your repositories"
          title="Private repositories this GitHub sign-in can reach"
          value=""
          onchange={(e) => {
            if (e.currentTarget.value) repo = e.currentTarget.value;
            e.currentTarget.value = "";
          }}
        >
          <option value="" disabled>Your repositories</option>
          {#each brain.repos as r (r.name)}<option value={r.name}>{r.name}</option>{/each}
        </select>
      {/if}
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
  .other-account {
    margin-top: 4px;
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
