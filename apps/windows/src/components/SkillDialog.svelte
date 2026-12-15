<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { describeError } from "../lib/errors";
  import { agentName, type InventoryItem } from "../lib/agentInventory";
  import type { SkillTool } from "../lib/types";
  import { adoptionPreview } from "../lib/install";

  let { mode, item, agents, onclose }: {
    mode: "install" | "remove" | "adopt"; item: InventoryItem | null; agents: string[]; onclose: () => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let source = $state("");
  let names = $state("");
  let chosen = $state<string[]>([]);
  let same = $state<boolean | null>(null);
  let busy = $state(false);
  let error = $state("");
  onMount(() => {
    chosen = [...agents];
    source = mode === "adopt" ? item?.sourceHint ?? "" : "";
    dialog.showModal();
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    busy = true;
    error = "";
    try {
      let skill: SkillTool["skill"];
      if (mode === "install") {
        if (!chosen.length) return;
        skill = { install: { source, names: names.split(/[,\s]+/).filter(Boolean), agents: chosen } };
      } else if (!item) return;
      else if (mode === "remove") skill = { remove: item.name };
      else if (same === null) {
        const result = await api.json<{ same: boolean }>(adoptionPreview(item.name, source));
        if (typeof result.same !== "boolean") throw new Error("Missing comparison result");
        same = result.same;
        return;
      } else skill = { adopt: { name: item.name, source } };
      await api.installStart({ skill });
      dialog.close();
    } catch (e) {
      error = describeError(e, "Couldn't manage skill").text;
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="skill-title" {onclose}>
  <form onsubmit={submit}>
    <h2 id="skill-title">{mode === "install" ? "Install skill" : mode === "remove" ? `Remove ${item?.name}?` : `Set source for ${item?.name}`}</h2>
    {#if mode === "remove"}
      <p>This removes the skill from {item?.agents.map((a) => agentName(a.agent)).join(", ")}.</p>
    {:else}
      <label>Source <input required placeholder="owner/repo or HTTPS URL" disabled={busy} bind:value={source} oninput={() => { same = null; error = ""; }} /></label>
      {#if mode === "install"}
        <label>Skill names <input placeholder="Comma separated, blank for all" bind:value={names} /></label>
        {#each agents as id}
          <label><input type="checkbox" bind:group={chosen} value={id} /> {agentName(id)}</label>
        {/each}
      {:else if same !== null}
        <p>{same ? "The repo’s copy matches yours." : "The repo’s copy differs from yours. Adopting replaces your changes. The install window will show where HaryX saved your backup."}</p>
      {/if}
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
    <footer>
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={busy || (mode === "install" && !chosen.length)}>
        {busy ? "Working…" : mode === "remove" ? "Remove" : mode === "install" ? "Install" : same === null ? "Compare" : "Adopt"}
      </button>
    </footer>
  </form>
</dialog>

<style>
  dialog { width: min(440px, calc(100vw - 32px)); border: 1px solid var(--separator); border-radius: var(--radius-card); background: var(--surface); color: inherit; padding: 22px; }
  dialog::backdrop { background: rgb(0 0 0 / 0.3); }
  form { display: grid; gap: 12px; overflow-wrap: anywhere; }
  input:not([type="checkbox"]) { display: block; width: 100%; margin-top: 5px; }
  footer { display: flex; justify-content: flex-end; gap: 8px; }
</style>
