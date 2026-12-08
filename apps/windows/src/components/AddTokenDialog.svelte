<script lang="ts">
  // Registers a setup token or API key without a browser login. Mirrors macOS AddAccountSheet's
  // token mode; the token travels on stdin, never in the command line.
  import { onMount } from "svelte";
  import { actions } from "../lib/actions";
  import { store } from "../lib/store.svelte";
  import { cleanToken, tokenProblem } from "../lib/token";
  import { displayName } from "../lib/tide";
  import type { Account } from "../lib/types";
  import SetupTokenTerminal from "./SetupTokenTerminal.svelte";

  let {
    onclose,
    replacing = null,
  }: {
    onclose: () => void;
    /** The account a token replaces in its own slot, keeping its settings; null to add a new one. */
    replacing?: Account | null;
  } = $props();

  let dialog: HTMLDialogElement;
  let token = $state("");
  // A replacement fixes the slot and email to the account's; later edits are not offered.
  // svelte-ignore state_referenced_locally
  let email = $state(replacing?.email ?? "");
  // svelte-ignore state_referenced_locally
  let useSlot = $state(replacing !== null);
  // svelte-ignore state_referenced_locally
  let slot = $state(replacing?.number ?? 1);
  // svelte-ignore state_referenced_locally
  let overwrite = $state(replacing !== null);

  let problem = $derived(tokenProblem(token));
  let canAdd = $derived(cleanToken(token).length > 0 && !problem && !store.busy);

  onMount(() => dialog.showModal());

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!canAdd) return;
    if (await actions.addToken(token, useSlot ? slot : null, email.trim(), overwrite)) dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="add-token-title" onclose={onclose}>
  <form onsubmit={add}>
    {#if replacing}
      <h2 id="add-token-title">Replace {displayName(replacing)} with a setup token</h2>
      <p class="caption secondary">
        Account {replacing.number} ({replacing.email}) will use a setup token instead of its browser login. Its alias,
        groups, priority and folder mappings are kept. <code>claude setup-token</code> runs below; sign in there as
        {replacing.email}.
      </p>
    {:else}
    <h2 id="add-token-title">Add Setup Token or API Key</h2>
    <p class="caption secondary">
      Registers an <code>sk-ant-oat01-…</code> setup token or an <code>sk-ant-api03-…</code> API key.
      <code>claude setup-token</code> runs below; when it prints the token, the token is filled in. Or paste one you
      already have. The token is passed over stdin and never appears in process arguments.
    </p>
    {/if}
    <!-- The printed token wins over anything typed: it is the one Claude issued. -->
    <SetupTokenTerminal ontoken={(printed) => (token = printed)} />
    <label class="field">
      <span>Token</span>
      <input
        type="password"
        bind:value={token}
        autocomplete="off"
        spellcheck="false"
        aria-invalid={problem ? "true" : undefined}
        aria-describedby={problem ? "add-token-problem" : undefined}
      />
    </label>
    {#if problem}<p id="add-token-problem" class="caption problem" role="alert">{problem}</p>{/if}
    {#if !replacing}
    <label class="field">
      <span>Email</span>
      <input type="email" bind:value={email} placeholder="Label (optional)" autocomplete="off" />
    </label>
    <label class="check"><input type="checkbox" bind:checked={useSlot} /> Choose slot</label>
    {/if}
    {#if useSlot && !replacing}
      <label class="field">
        <span>Slot</span>
        <input type="number" min="1" max="99" bind:value={slot} />
      </label>
      <label class="check"><input type="checkbox" bind:checked={overwrite} /> Overwrite if the slot is taken</label>
    {/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!canAdd}>{replacing ? "Replace" : "Add"}</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(540px, calc(100vw - 32px));
    padding: 20px;
    border: 1px solid var(--separator);
    border-radius: var(--radius-card);
    background: var(--surface);
    color: inherit;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.3);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  p {
    margin: 0;
  }
  .problem {
    color: var(--red-text);
  }
  .field {
    display: grid;
    grid-template-columns: 60px 1fr;
    align-items: center;
    gap: 8px;
  }
  .field input {
    min-width: 0;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
