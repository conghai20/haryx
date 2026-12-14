<script lang="ts">
  // The three ways git gets in to GitHub for Second brain: the WeCoAp GitHub link (opens the
  // browser), the gh CLI, or a pasted token. Shown when the status says there is none, and on an
  // auth error.
  import { brain } from "../lib/brain.svelte";
  import BrainTokenDialog from "./BrainTokenDialog.svelte";

  let pasting = $state(false);
</script>

<div class="sign-in caption">
  <span>git needs a way in to GitHub. Choose one:</span>
  <button disabled={!!brain.busy} onclick={() => brain.signIn("Waiting for the browser", { action: "authWecoap" })}>Use my WeCoAp GitHub</button>
  <span>or run <code>gh auth login</code></span>
  <button disabled={!!brain.busy} title="After signing in with gh in a terminal" onclick={() => void brain.load()}>Check again</button>
  <span>or</span>
  <button disabled={!!brain.busy} onclick={() => (pasting = true)}>Paste a token…</button>
</div>

{#if pasting}
  <BrainTokenDialog onclose={() => (pasting = false)} />
{/if}

<style>
  .sign-in {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    padding: 8px 0;
  }
  code {
    font-family: var(--font-mono);
  }
</style>
