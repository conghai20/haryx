<script lang="ts">
  // The install window: one tool's installer on the backend's pseudo-terminal (the sign-in
  // window's runs, `login.rs`), the step it is on over a progress staff, a field for an answer it
  // asks for, and Cancel. Its output sits behind "Show details", opened by a failure.
  // Closing the window cancels the run.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "../lib/api";
  import { hasDetails, installProgress } from "../lib/runProgress";
  import type { LoginView } from "../lib/types";
  import Lockup from "../components/Lockup.svelte";
  import RunProgress from "../components/RunProgress.svelte";
  import RunDetails from "../components/RunDetails.svelte";

  const id = Number(new URLSearchParams(location.search).get("id"));

  let run = $state<LoginView | null>(null);
  let input = $state("");
  let error = $state<string | null>(null);
  let detailsOpen = $state(false);

  let running = $derived(!run || run.state === "running");
  let progress = $derived(installProgress(run));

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
    if (run?.state === "failed") detailsOpen = true;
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
  <div class="brand"><Lockup size={20} /></div>

  <h1>{run?.title ?? "Install"}</h1>

  <RunProgress {progress} />

  {#if run && hasDetails(run)}
    <RunDetails text={run.text} label="Installer output" bind:open={detailsOpen} />
  {/if}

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
        <button onclick={() => copy(run?.text ?? "")}>Copy output</button>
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
    padding: 16px 20px;
    user-select: text;
  }

  .brand {
    padding-bottom: 10px;
    border-bottom: 1px solid var(--separator);
  }

  h1 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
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
    font-family: var(--font-mono);
  }

  footer {
    margin-top: auto;
  }

  .spacer {
    flex: 1;
  }
</style>
