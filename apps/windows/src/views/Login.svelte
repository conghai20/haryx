<script lang="ts">
  // The sign-in window: one `haryx ai login` run (or an Antigravity one, `haryx ai --provider
  // antigravity login N --until-signed-in`) on the backend's pseudo-terminal, its sign-in link,
  // and a field for the code the sign-in page shows. The step it waits on sits over a progress
  // staff; its output is behind "Show details", opened by a failure. Closing the window cancels the run.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../lib/api";
  import { hasDetails, signInProgress } from "../lib/runProgress";
  import type { LoginView } from "../lib/types";
  import Lockup from "../components/Lockup.svelte";
  import RunProgress from "../components/RunProgress.svelte";
  import RunDetails from "../components/RunDetails.svelte";

  const id = Number(new URLSearchParams(location.search).get("id"));
  /** Transcript lines shown under a failure. */
  const FAILURE_LINES = 6;

  let run = $state<LoginView | null>(null);
  let input = $state("");
  let copied = $state(false);
  let error = $state<string | null>(null);
  let outputOpen = $state(false);

  let running = $derived(run?.state === "running");
  let progress = $derived(signInProgress(run));
  let lastLines = $derived(
    (run?.text ?? "")
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l)
      .slice(-FAILURE_LINES)
      .join("\n"),
  );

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

  $effect(() => {
    if (run?.state === "failed") outputOpen = true;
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

<main class="login">
  <div class="brand"><Lockup size={20} /></div>

  <header>
    <div>
      <h1>{run?.title ?? "Sign in"}</h1>
      <p class="secondary">
        {#if run?.antigravity}
          Antigravity CLI is signing you in with Google. Your browser should open; sign in there with
          the Google account for this profile.
        {:else}
          Claude Code is signing you in. Your browser should open; sign in there with your own account.
        {/if}
      </p>
    </div>
  </header>

  <RunProgress {progress} />

  {#if !run || running}
    {#if run?.url}
      <section class="box" aria-label="Sign-in link">
        <p class="caption secondary">Sign-in link</p>
        <p class="link" title={run.url}>{run.url}</p>
        <div class="row">
          <button onclick={() => attempt(() => api.loginOpen(id))}>Open in browser</button>
          <button
            onclick={async () => {
              await copy(run?.url ?? "");
              copied = !error;
            }}>{copied ? "Copied" : "Copy link"}</button
          >
        </div>
        <p class="caption tertiary">Only open this link yourself. Never send it to someone else to sign in for you.</p>
      </section>
    {/if}

    <form class="box" onsubmit={submit}>
      <label for="code" class="caption secondary">
        {run?.awaitingAnswer
          ? "Answer (y or n)"
          : run?.antigravity
            ? "Paste the authorization code the Google page shows"
            : "If the sign-in page shows a code, paste it here"}
      </label>
      <div class="row">
        <!-- svelte-ignore a11y_autofocus -->
        <input
          id="code"
          class="code"
          autocomplete="off"
          spellcheck="false"
          autofocus
          placeholder={run?.awaitingAnswer ? "y / n" : run?.antigravity ? "Authorization code" : "Code"}
          bind:value={input}
          disabled={!run}
        />
        <button class="primary" type="submit" disabled={!run || !input.trim()}>Submit</button>
      </div>
    </form>
  {:else if run.state === "failed" && lastLines && !outputOpen}
    <pre class="last-lines" aria-label="Last lines of output">{lastLines}</pre>
  {/if}

  {#if error}<div class="banner error" role="alert">{error}</div>{/if}

  {#if run && hasDetails(run)}
    <RunDetails text={run.text} label="Terminal output" bind:open={outputOpen} />
  {/if}

  <footer class="row">
    <button onclick={() => copy(run?.text ?? "")}>Copy output</button>
    <span class="spacer"></span>
    {#if running}
      <button onclick={() => attempt(() => api.loginCancel(id))}>Cancel</button>
    {:else}
      <button class="primary" onclick={close}>Done</button>
    {/if}
  </footer>
</main>

<style>
  .login {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 20px;
    overflow-y: auto;
    user-select: text;
  }

  .brand {
    padding-bottom: 10px;
    border-bottom: 1px solid var(--separator);
  }

  header {
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }

  h1 {
    margin: 0 0 2px;
    font-size: 16px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  header p {
    margin: 0;
  }

  .box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: var(--radius-card);
    background: var(--surface);
  }

  .box p {
    margin: 0;
  }

  .link {
    font-family: var(--font-mono);
    font-size: 11px;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .code {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
  }

  pre {
    margin: 0;
    padding: 8px;
    max-height: 140px;
    overflow: auto;
    border-radius: var(--radius-control);
    background: var(--fill);
    font: 11px/1.4 var(--font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  footer {
    margin-top: auto;
  }

  .spacer {
    flex: 1;
  }
</style>
