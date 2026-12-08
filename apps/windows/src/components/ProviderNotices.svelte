<script lang="ts">
  // A provider section's banners on Accounts: its CLI missing or too old (with Install and Check
  // Again), the last failed command, a switch's warnings, and Codex's unknown sign-in.
  import { actions } from "../lib/actions";
  import { antigravity } from "../lib/antigravity.svelte";
  import { codexProblem } from "../lib/codex";
  import { codex } from "../lib/codex.svelte";
  import { doctorProblem } from "../lib/gemini";
  import { gemini } from "../lib/gemini.svelte";
  import { store } from "../lib/store.svelte";
  import Icon from "./Icon.svelte";

  let { id }: { id: string } = $props();

  type Notice = { text: string; detail?: string; error?: boolean; dismiss?: () => void; install?: "gemini" | "antigravity"; recheck?: () => void; save?: boolean };

  let notices = $derived.by((): Notice[] => {
    const out: Notice[] = [];
    if (id === "codex") {
      const problem = codexProblem(codex.doctor);
      if (problem) out.push({ text: codex.doctor && !codex.doctor.installed ? `${problem} Install it: ${codex.doctor.install}` : problem, recheck: () => codex.checkDoctor() });
      if (codex.error) out.push({ text: codex.error.text, detail: codex.error.detail, error: true, dismiss: () => (codex.error = null) });
      if (codex.warning) out.push({ text: codex.warning, dismiss: () => (codex.warning = null) });
      if (codex.unknown) out.push({ text: codex.unknown, save: true });
    } else if (id === "gemini") {
      const problem = gemini.doctor ? doctorProblem(gemini.doctor) : null;
      if (problem) out.push({ text: `${problem} ${gemini.doctor?.install ?? ""}`, install: "gemini", recheck: () => gemini.checkDoctor() });
      if (gemini.error) out.push({ text: gemini.error.text, detail: gemini.error.detail, error: true, dismiss: () => (gemini.error = null) });
      if (gemini.warnings.length) out.push({ text: gemini.warnings.join(" "), dismiss: () => (gemini.warnings = []) });
    } else if (id === "antigravity") {
      if (antigravity.problem) out.push({ text: `${antigravity.problem} ${antigravity.doctor?.install ?? ""}`, install: "antigravity", recheck: () => antigravity.checkDoctor() });
      if (antigravity.error) out.push({ text: antigravity.error.text, detail: antigravity.error.detail, error: true, dismiss: () => (antigravity.error = null) });
    }
    return out;
  });
</script>

{#each notices as n (n.text)}
  <div class="banner" class:error={n.error} role={n.error ? "alert" : "status"} title={n.detail}>
    <span>{n.text}</span>
    {#if n.install}<button class="mini" onclick={() => actions.install(n.install!)}>Install {n.install === "gemini" ? "Gemini" : "Antigravity"} CLI</button>{/if}
    {#if n.recheck}<button class="mini" onclick={n.recheck}>Check Again</button>{/if}
    {#if n.save}<button class="mini primary" disabled={!!store.busy} onclick={() => codex.importCurrent()}>Save as New Account</button>{/if}
    {#if n.dismiss}
      <button class="plain dismiss" aria-label="Dismiss" title="Dismiss" onclick={n.dismiss}><Icon name="close" size={12} /></button>
    {/if}
  </div>
{/each}

<style>
  .banner {
    grid-column: 1 / -1;
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .banner > span {
    flex: 1;
  }
  .dismiss {
    padding: 2px 4px;
  }
</style>
