<script lang="ts">
  // Remove a CI secret target: stop keeping it, and optionally delete the secret on GitHub or GitLab too.
  // Mirrors macOS's confirmation (Remove / Remove and delete secret / Cancel).
  import { onMount } from "svelte";
  import { ciSecrets } from "../lib/ci.svelte";
  import type { CiTarget } from "../lib/ci";
  import { forgeName, placeText } from "../lib/ci";

  let { target, onclose }: { target: CiTarget; onclose: () => void } = $props();

  let forge = $derived(forgeName(target.forge));
  let dialog: HTMLDialogElement;

  onMount(() => dialog.showModal());

  async function remove(deleteSecret: boolean) {
    dialog.close();
    await ciSecrets.remove(target, deleteSecret);
  }
</script>

<dialog bind:this={dialog} aria-labelledby="remove-ci-title" aria-describedby="remove-ci-body" onclose={onclose}>
  <h2 id="remove-ci-title">Remove {target.secret} on {placeText(target)}?</h2>
  <p id="remove-ci-body" class="caption secondary">
    HaryX stops keeping this secret current. Remove leaves the secret on {forge} with the token it holds now; Remove and
    delete secret also deletes it there, so workflows that use it stop working.
  </p>
  <div class="buttons">
    <button type="button" class="destructive" onclick={() => remove(true)}>Remove and delete secret</button>
    <span class="spacer"></span>
    <button type="button" onclick={() => dialog.close()}>Cancel</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button type="button" class="primary" autofocus onclick={() => remove(false)}>Remove</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(440px, calc(100vw - 32px));
    padding: 20px;
    border: 1px solid var(--separator);
    border-radius: var(--radius-card);
    background: var(--surface);
    color: inherit;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.3);
  }
  h2 {
    margin: 0 0 8px;
    font-size: 16px;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0 0 14px;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
</style>
