<script lang="ts">
  // The preview before sharing skills or MCP servers with a coding agent: the CLI's dry run, one
  // line per action (writes ticked, replacements unticked, skips with their reason), then "Share N"
  // applies only the ticked names. Mirrors macOS AgentShareSheet.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { describeError } from "../lib/errors";
  import { agentName } from "../lib/agentInventory";
  import {
    actionNotes, actionWords, applyArgs, defaultTicked, parseSharePlan, parseShareRun, previewArgs, secretWords,
    type ShareAction, type SharePlan, type ShareRequest,
  } from "../lib/agentShare";

  let { request, onclose, onapplied }: { request: ShareRequest; onclose: () => void; onapplied: (plan: SharePlan) => void } = $props();

  /** How long a snippet's Copy button says "Copied". */
  const COPIED_MS = 1500;

  let dialog: HTMLDialogElement;
  let plan = $state<SharePlan | null>(null);
  let ticked = $state<Record<string, boolean>>({});
  let loading = $state(false);
  let applying = $state(false);
  let error = $state<string | null>(null);
  /** What Retry repeats: the preview, or the apply that failed. */
  let failedStep = $state<"preview" | "apply">("preview");
  let copied = $state<string | null>(null);

  let who = $derived(agentName(request.to));
  let noun = $derived(request.kind === "mcp" ? "MCP servers" : "skills");
  let groups = $derived.by(() => {
    const actions = plan?.actions ?? [];
    return [
      { title: null, list: actions.filter((a) => a.action === "link" || a.action === "copy" || a.action === "add") },
      { title: "Replace a different copy", list: actions.filter((a) => a.action === "replace") },
      { title: "Skipped", list: actions.filter((a) => a.action === "skip") },
    ].filter((g) => g.list.length > 0);
  });
  let chosen = $derived(plan?.actions.filter((a) => a.action !== "skip" && ticked[a.name]) ?? []);

  onMount(() => {
    dialog.showModal();
    void preview();
  });

  async function preview() {
    loading = true;
    error = null;
    try {
      const next = parseSharePlan(await api.json<unknown>(previewArgs(request)));
      ticked = Object.fromEntries(next.actions.map((a) => [a.name, defaultTicked(a, request)]));
      plan = next;
    } catch (e) {
      failedStep = "preview";
      error = describeError(e, "Couldn't plan the share").text;
    } finally {
      loading = false;
    }
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    void apply();
  }

  async function apply() {
    if (chosen.length === 0 || applying) return;
    applying = true;
    error = null;
    try {
      const done = parseShareRun(await api.haryx(applyArgs(request, chosen)));
      onapplied(done);
      dialog.close();
    } catch (err) {
      failedStep = "apply";
      error = describeError(err, "Couldn't share").text;
    } finally {
      applying = false;
    }
  }

  async function copy(a: ShareAction) {
    try {
      await navigator.clipboard.writeText(a.snippet ?? "");
      copied = a.name;
      setTimeout(() => (copied = copied === a.name ? null : copied), COPIED_MS);
    } catch (e) {
      error = describeError(e, "Couldn't copy the block").text;
    }
  }

  const kindWords = (a: ShareAction) => (a.kind === "mcp" ? "MCP server" : "Skill");
</script>

<dialog bind:this={dialog} aria-labelledby="agent-share-title" onclose={onclose} oncancel={(e) => applying && e.preventDefault()}>
  <form onsubmit={submit}>
    <header>
      <h2 id="agent-share-title">Share {noun} with {who}</h2>
      <p class="caption secondary">Everything written is backed up first; Undo restores it.</p>
    </header>

    <div class="body">
      {#if loading}
        <p class="caption secondary" role="status" aria-busy="true">Working out what {who} lacks…</p>
      {:else if plan && plan.actions.length === 0}
        <p class="secondary">Nothing to share: {who} already has every one of these {noun}.</p>
      {:else if plan}
        {#each groups as g (g.title)}
          <section aria-label={g.title ?? "Add"}>
            {#if g.title}<h3>{g.title}</h3>{/if}
            {#each g.list as a (a.kind + a.name)}
              <div class="line">
                {#if a.action === "skip"}
                  <span class="box" aria-hidden="true"></span>
                {:else}
                  <input type="checkbox" id="share-{a.kind}-{a.name}" bind:checked={ticked[a.name]} disabled={applying} />
                {/if}
                <div class="what">
                  <label class="title" for={a.action === "skip" ? undefined : `share-${a.kind}-${a.name}`}>
                    <span class="name truncate" title={a.name}>{a.name}</span>
                    <span class="caption tertiary">{kindWords(a)}</span>
                  </label>
                  <span class="caption secondary wrap">{actionWords(a)}</span>
                  {#if a.secret}<span class="caption warn wrap">{secretWords(a)}</span>{/if}
                  {#each actionNotes(a) as n (n)}<span class="caption tertiary wrap">{n}</span>{/each}
                  {#if a.snippet}
                    <div class="snippet">
                      <pre>{a.snippet}</pre>
                      <button type="button" class="mini" onclick={() => copy(a)}>{copied === a.name ? "Copied" : "Copy"}</button>
                    </div>
                  {/if}
                </div>
              </div>
            {/each}
          </section>
        {/each}
      {/if}
      {#if error}
        <div class="banner error" role="alert">
          <span class="grow">{error}</span>
          <button type="button" class="mini" onclick={() => (failedStep === "preview" ? preview() : apply())}>Retry</button>
        </div>
      {/if}
    </div>

    <div class="buttons">
      <button type="button" disabled={applying} onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={loading || applying || chosen.length === 0}>
        {applying ? "Sharing…" : `Share ${chosen.length}`}
      </button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    padding: 0;
    border: 1px solid var(--separator);
    border-radius: var(--radius-card);
    background: var(--surface);
    color: inherit;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.3);
  }
  /* Header and buttons stay put; the lines scroll inside the dialog. */
  form {
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 34px);
  }
  header {
    padding: 20px 20px 10px;
  }
  h2 {
    margin: 0 0 4px;
    font-size: 15px;
    font-weight: 600;
  }
  p {
    margin: 0;
  }
  .body {
    flex: 1;
    min-height: 80px;
    overflow-y: auto;
    padding: 0 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  section {
    display: flex;
    flex-direction: column;
  }
  h3 {
    margin: 4px 0 2px;
    font-size: 12px;
    font-weight: 600;
    color: var(--label-2);
  }
  .line {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 0;
    border-top: 1px solid var(--separator);
    min-width: 0;
  }
  .line input,
  .box {
    flex: none;
    margin: 2px 0 0;
    width: 14px;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .name {
    font-family: var(--font-mono);
    min-width: 0;
  }
  .wrap {
    overflow-wrap: anywhere;
  }
  .warn {
    color: var(--amber-text);
  }
  .snippet {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-top: 4px;
  }
  pre {
    flex: 1;
    min-width: 0;
    margin: 0;
    padding: 8px;
    border-radius: var(--radius-control);
    background: var(--fill);
    font-family: var(--font-mono);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 20px 20px;
  }
</style>
