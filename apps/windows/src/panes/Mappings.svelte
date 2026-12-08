<script lang="ts">
  // Folder mappings (macOS `MappingsPane`): folders whose plain `haryx ai run` uses a set account.
  // Lists them with that account's mascot, runs Claude in one, removes one, and maps a new folder.
  import { actions } from "../lib/actions";
  import { store } from "../lib/store.svelte";
  import { tildePath } from "../lib/text";
  import { displayName } from "../lib/tide";
  import Mascot from "../components/Mascot.svelte";
  import Setting from "../components/Setting.svelte";

  let newSlot = $state("");

  async function chooseAndMap() {
    const a = store.accounts.find((x) => String(x.number) === newSlot);
    if (!a) return;
    const folder = await actions.chooseFolder("Map");
    if (folder) await actions.map(a, folder);
  }
</script>

<section class="settings-section" aria-labelledby="m-list">
  <div class="settings-head"><h2 id="m-list">Mapped folders</h2></div>
  {#if store.mappings.length === 0}
    <p class="settings-note">No folders mapped. Mapped folders run Claude as their account with plain <code>haryx ai run</code>.</p>
  {:else}
    {#each store.mappings as m (m.path)}
      {@const a = store.accountFor(m)}
      <div class="setting">
        {#if a}<Mascot account={a} size={28} />{:else}<span class="no-mascot"></span>{/if}
        <span class="setting-words">
          <span class="mono truncate" title={m.path}>{tildePath(m.path)}</span>
          <span class="caption">{a ? `Account ${a.number}: ${displayName(a)}` : `${m.email} (not managed)`}</span>
        </span>
        <span class="setting-control">
          <button onclick={() => actions.terminal({ kind: "run-mapped" }, m.path)}>Run Claude</button>
          <button class="destructive" disabled={!!store.busy} aria-label="Unmap {m.path}" onclick={() => actions.unmap(m.path)}>Unmap</button>
        </span>
      </div>
    {/each}
    {#if store.mappings.some((m) => tildePath(m.path).startsWith("~"))}<p class="settings-note">~ is your home folder.</p>{/if}
  {/if}
</section>

<section class="settings-section" aria-labelledby="m-new">
  <div class="settings-head"><h2 id="m-new">Map a folder</h2></div>
  <Setting
    label="Account"
    caption={newSlot === "" ? "Choose an account first, then the folder that runs Claude as it." : "Then choose the folder; Claude run there uses this account."}
    for="map-account"
  >
    <select id="map-account" bind:value={newSlot}>
      <option value="">Choose…</option>
      {#each store.accounts as a (a.number)}<option value={String(a.number)}>{a.number}: {displayName(a)}</option>{/each}
    </select>
  </Setting>
  <div class="setting-actions">
    <button class="primary" disabled={newSlot === "" || !!store.busy} onclick={chooseAndMap}>Choose folder and map…</button>
  </div>
</section>

<style>
  .no-mascot {
    width: 28px;
    flex: none;
  }
  .mono {
    font-family: var(--font-mono);
  }
</style>
