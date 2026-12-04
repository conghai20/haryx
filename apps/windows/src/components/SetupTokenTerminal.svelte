<script lang="ts">
  // `claude setup-token`, run inside the Add Setup Token dialog on the backend's pseudo-terminal:
  // its sign-in link, a field for the code the browser shows, and its output. The token it prints
  // goes to `ontoken`, so the browser's sign-in code is never mistaken for it. Mirrors macOS
  // SetupTokenTerminal.
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { actions } from "../lib/actions";
  import { api } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import type { LoginView } from "../lib/types";

  let { ontoken }: { ontoken: (token: string) => void } = $props();

  let id = $state<number | null>(null);
  let run = $state<LoginView | null>(null);
  let code = $state("");
  let error = $state<string | null>(null);
  let copied = $state(false);
  let tokenCopied = $state(false);
  /** Set when a code went to the run, until its output moves on. */
  let sendNote = $state<string | null>(null);
  let outputEl = $state<HTMLPreElement | null>(null);

  let running = $derived(run?.state === "running");
  /** The last few lines printed: where Claude Code's current state shows. */
  let recent = $derived((run?.text ?? "").split("\n").slice(-3));
  /** Claude Code rejected the code and waits for Return to start a new sign-in. */
  let awaitingRetry = $derived(recent.some((l) => l.includes("Enter to retry")));
  /** Claude Code has the code and is finishing the sign-in. */
  let finishing = $derived(recent.some((l) => l.includes("Finishing")));
  // From the raw output (the backend reads it): Claude Code may clear its screen after printing it.
  let printed = $derived(run?.token ?? null);
  /** It could not start: say why and, when `haryx ai doctor` finds no Claude Code, offer its fix. */
  let startFailed = $state(false);
  let claudeMissing = $derived(startFailed && store.claudeSetup?.claude === null);
  let status = $derived.by(() => {
    if (startFailed) return "claude setup-token could not start.";
    if (!run) return "Starting claude setup-token…";
    if (run.state === "running") {
      if (awaitingRetry) {
        return "Claude Code didn't accept that code (its message is below). Retry opens a new sign-in; use the code from that one.";
      }
      if (finishing) return "Code received. Claude Code is finishing the sign-in…";
      return run.text.includes("prompted")
        ? "Sign in in the browser, then paste the code it shows here — not into Token."
        : "Starting claude setup-token… your browser should open.";
    }
    if (printed) return "Token received and filled in below.";
    if (run.state === "succeeded") return "claude setup-token finished without printing a token.";
    if (run.state === "failed") return "claude setup-token failed. Its output is below.";
    return "Cancelled.";
  });

  let disposed = false;

  async function start() {
    error = null;
    startFailed = false;
    try {
      const started = await api.setupTokenStart();
      if (disposed) return api.loginDispose(started);
      id = started;
      run = (await api.loginGet(started)) ?? run;
    } catch (e) {
      error = `Couldn't start claude setup-token: ${String(e)}`;
      startFailed = true;
      await store.checkClaudeSetup();
    }
  }

  onMount(() => {
    const off = listen<LoginView>("setup-token", (e) => {
      if (e.payload.id === id) run = e.payload;
    });
    void start();
    return () => {
      disposed = true;
      off.then((f) => f());
      if (id !== null) api.loginDispose(id).catch(() => {});
    };
  });

  $effect(() => {
    if (printed) ontoken(printed);
  });

  // Keep the newest output in view; new output also answers a pending "Code sent".
  $effect(() => {
    void run?.text;
    sendNote = null;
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

  function send() {
    const line = code.trim();
    if (!line || id === null) return;
    const run = id;
    attempt(async () => {
      await api.loginSend(run, line);
      code = "";
      sendNote = "Code sent. Waiting for Claude Code…";
    });
  }

  function retry() {
    if (id === null) return;
    const run = id;
    attempt(async () => {
      await api.loginEnter(run);
      sendNote = "Starting a new sign-in…";
    });
  }
</script>

<section class="terminal" aria-label="claude setup-token">
  <p class="caption secondary" role="status">{status}</p>
  {#if printed}
    <div class="token" role="status">
      <p class="caption"><strong>Setup token</strong></p>
      <p class="token-text">{printed}</p>
      <div class="row">
        <button
          type="button"
          onclick={() =>
            attempt(async () => {
              await navigator.clipboard.writeText(printed ?? "");
              tokenCopied = true;
            })}>{tokenCopied ? "Copied" : "Copy token"}</button
        >
        <span class="caption secondary">Filled in below. Valid for one year; keep it secret.</span>
      </div>
    </div>
  {/if}
  {#if running && run?.url && id !== null}
    <div class="link">
      <p class="url caption" title={run.url}>{run.url}</p>
      <div class="row">
        <button type="button" onclick={() => attempt(() => api.loginOpen(id!))}>Open in browser</button>
        <button
          type="button"
          onclick={() =>
            attempt(async () => {
              await navigator.clipboard.writeText(run?.url ?? "");
              copied = true;
            })}>{copied ? "Copied" : "Copy link"}</button
        >
      </div>
    </div>
  {/if}
  {#if running && awaitingRetry}
    <div class="row"><button type="button" onclick={retry}>Retry</button></div>
  {:else if running}
    <div class="row">
      <input
        class="code"
        aria-label="Code from the browser"
        placeholder="Code from the browser"
        autocomplete="off"
        spellcheck="false"
        bind:value={code}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            send();
          }
        }}
      />
      <button type="button" disabled={!code.trim()} onclick={send}>Send</button>
    </div>
  {/if}
  {#if running && sendNote}<p class="caption secondary" role="status">{sendNote}</p>{/if}
  {#if error}<p class="caption problem" role="alert">{error}</p>{/if}
  {#if startFailed}
    <div class="row">
      {#if claudeMissing}
        <button type="button" class="primary" onclick={() => actions.terminal({ kind: "install-claude" })}>Install Claude Code</button>
      {/if}
      <button type="button" onclick={start}>Try again</button>
    </div>
  {/if}
  <!-- Without trailing blank rows, so the newest line sits at the bottom of the view. -->
  <pre bind:this={outputEl}>{run?.text.trimEnd() || "Starting…"}</pre>
</section>

<style>
  .terminal {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  p {
    margin: 0;
  }
  .row {
    display: flex;
    gap: 6px;
  }
  .code {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono, ui-monospace, monospace);
  }
  .problem {
    color: var(--red);
  }
  .token {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border: 1px solid var(--separator);
    border-radius: 6px;
  }
  .token .row {
    align-items: center;
  }
  .token-text {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 11px;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .link {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .url {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono, ui-monospace, monospace);
  }
  /* The run's screen as a terminal shows it: lines are not wrapped, so it scrolls sideways. */
  pre {
    margin: 0;
    height: 150px;
    overflow: auto;
    padding: 6px 8px;
    border: 1px solid var(--separator);
    border-radius: 6px;
    font-size: 11px;
    white-space: pre;
  }
</style>
