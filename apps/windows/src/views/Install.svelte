<script lang="ts">
  // The install window: one tool's installer on the backend's pseudo-terminal (the sign-in
  // window's runs, `login.rs`), its live output, a field for an answer it asks for, and Cancel.
  // Closing the window cancels the run.
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../lib/api";
  import { installingText } from "../lib/install";
  import type { LoginView } from "../lib/types";

  const id = Number(new URLSearchParams(location.search).get("id"));

  let run = $state<LoginView | null>(null);
  let input = $state("");
  let error = $state<string | null>(null);
  let outputEl = $state<HTMLPreElement | null>(null);

  let running = $derived(!run || run.state === "running");

  onMount(() => {
    const off = listen<LoginView>("login", (e) => {
      if (e.payload.id === id) run = e.payload;
    });
    api
      .loginGet(id)
      .then((v) => (run = v ?? run))
      .catch((e) => (error = String(e)));
    return () => {
      off.then((f) => f());
    };
  });

  // Keep the newest output in view.
  $effect(() => {
    void run?.text;
    tick().then(() => outputEl?.scrollTo({ top: outputEl.scrollHeight }));
  });

  async function attempt(action: () => Promise<unknown>) {
    error = null;
    try {
      await action();
    } catch (e) {
      error = String(e);
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const line = input.trim();
    if (!line) return;
    attempt(async () => {
      await api.loginSend(id, line);
      input = "";
    });
  }

  const copy = (text: string) => attempt(() => navigator.clipboard.writeText(text));
  const close = () => attempt(() => getCurrentWindow().close());
</script>

<main class="install">
  <header>
    {#if running}<span class="spinner" aria-hidden="true"></span>{/if}
    <h1>{run?.title ?? "Install"}</h1>
  </header>

  {#if !run || running}
    <p class="status" role="status">{run?.install ? installingText(run.install) : "Starting…"}</p>
  {:else if run.state === "succeeded"}
    <p class="outcome ok" role="status">✓ {run.message}</p>
  {:else if run.state === "failed"}
    <p class="outcome failed" role="alert">⚠ {run.message}</p>
  {:else}
    <p class="outcome secondary" role="status">{run.message}</p>
  {/if}

  <pre bind:this={outputEl} aria-label="Installer output">{run?.text || "Starting…"}</pre>

  {#if running}
    <form class="row" onsubmit={submit}>
      <label for="answer" class="caption secondary">If the installer asks something, answer here</label>
      <input id="answer" class="answer" autocomplete="off" spellcheck="false" bind:value={input} disabled={!run} />
      <button type="submit" disabled={!run || !input.trim()}>Send</button>
    </form>
  {/if}

  {#if error}<div class="banner error" role="alert">{error}</div>{/if}

  <footer class="row">
    <span class="spacer"></span>
    {#if running}
      <button onclick={() => attempt(() => api.loginCancel(id))}>Cancel</button>
    {:else}
      {#if run?.state !== "succeeded"}
        <button onclick={() => copy(run?.text ?? "")}>Copy Output</button>
      {/if}
      <button class="primary" onclick={close}>Close</button>
    {/if}
  </footer>
</main>

<style>
  .install {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px;
    user-select: text;
  }

  header {
    display: flex;
    gap: 10px;
    align-items: center;
  }

  h1 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .status {
    margin: 0;
    color: var(--cyan-text);
  }

  .spinner {
    flex: none;
    width: 14px;
    height: 14px;
    border: 2px solid var(--track);
    border-top-color: var(--cyan);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .outcome {
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .outcome.ok {
    color: var(--cyan-text);
  }

  .outcome.failed {
    color: var(--amber-text);
  }

  pre {
    flex: 1;
    min-height: 80px;
    margin: 0;
    padding: 8px;
    overflow: auto;
    border-radius: var(--radius-control);
    background: var(--fill);
    font: 11px/1.4 ui-monospace, "Cascadia Mono", Consolas, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  form label {
    flex: none;
  }

  .answer {
    flex: 1;
    min-width: 0;
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
  }

  .spacer {
    flex: 1;
  }
</style>
