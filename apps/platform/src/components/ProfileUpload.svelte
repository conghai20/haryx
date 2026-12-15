<script lang="ts">
  // Upload a profile from this browser, as `haryx sync profile push` does: pick an export file
  // (`haryx ai profile export`), name it, and it is sealed to the sync key here before it leaves.
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { api } from "../lib/auth.svelte";
  import { ApiError } from "../lib/api";
  import { syncLock } from "../lib/synclock";
  import { fetchPart, MAX_PROFILES, nameFromFile, nameProblem, pushProfile, PushError } from "../lib/profilepush";
  import { size } from "../lib/profiles";

  let { taken, onUploaded }: { taken: readonly string[]; onUploaded: (name: string) => void } = $props();

  let file = $state<File | null>(null);
  let name = $state("");
  let busy = $state(false);
  let error = $state("");
  let sent = $state(0);
  let input: HTMLInputElement | undefined = $state();

  const problem = $derived(file ? nameProblem(name.trim()) : null);
  const replaces = $derived(taken.includes(name.trim()));
  const full = $derived(!replaces && taken.length >= MAX_PROFILES);

  function pick(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0] ?? null;
    file = f;
    error = "";
    if (f) name = nameFromFile(f.name);
  }

  async function upload(e: SubmitEvent) {
    e.preventDefault();
    const key = syncLock.key;
    if (!file || !key || problem || full) return;
    busy = true;
    error = "";
    try {
      sent = 0;
      const done = await pushProfile(api, fetchPart, key, name.trim(), file, Math.floor(Date.now() / 1000), (n) => (sent = n));
      file = null;
      name = "";
      if (input) input.value = "";
      await syncLock.refresh();
      onUploaded(done.name);
    } catch (err) {
      error =
        err instanceof PushError ? err.message
        : err instanceof ApiError && err.kind === "consent_required" ? "Turn on sync in Privacy before uploading."
        : err instanceof ApiError && err.code === "file_too_large" ? "This profile is over the 1 GB limit."
        : err instanceof TypeError ? "Could not reach the file store. Check your connection and try again."
        : "Could not upload this profile. Try again.";
    } finally {
      busy = false;
    }
  }
</script>

<form class="panel mt-4 grid max-w-5xl gap-4 p-6 sm:px-8 xl:mt-5" onsubmit={upload} aria-labelledby="upload-h">
  <div class="grid gap-1">
    <h2 id="upload-h" class="text-[15px] font-semibold">Upload a profile</h2>
    <p class="text-ink-2 text-sm">
      Pick a file made with <code class="font-mono text-[13px]">haryx ai profile export</code>. It is encrypted in this tab with
      your sync key before it's sent. Up to {MAX_PROFILES} are kept, 1 GB each; one with the same name is replaced.
    </p>
  </div>
  <div class="grid items-end gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,14rem)_auto]">
    <div class="grid gap-1.5">
      <Label for="profile-file">File</Label>
      <input
        bind:this={input}
        id="profile-file"
        type="file"
        accept=".haryx-profile"
        onchange={pick}
        class="border-field text-ink-2 file:bg-secondary file:text-ink hover:file:bg-accent h-10 w-full rounded-lg border text-sm file:mr-3 file:h-full file:cursor-pointer file:border-0 file:px-3 file:font-medium"
      />
    </div>
    <div class="grid gap-1.5">
      <Label for="profile-name">Name</Label>
      <Input id="profile-name" bind:value={name} disabled={!file} autocomplete="off" spellcheck={false} aria-invalid={problem ? "true" : undefined} />
    </div>
    <Button type="submit" disabled={!file || !!problem || full || busy}>{busy ? `Uploading… ${size(sent)}` : replaces ? "Replace" : "Upload"}</Button>
  </div>
  {#if problem}
    <p class="text-red-text text-sm" role="alert">{problem}</p>
  {:else if full && file}
    <p class="text-amber-text text-sm" role="alert">{MAX_PROFILES} profiles are already on the server. Upload with one of their names to replace it, or remove one from a Mac or PC.</p>
  {:else if replaces}
    <p class="text-ink-3 text-sm">Replaces the profile '{name.trim()}' on the server.</p>
  {/if}
  {#if error}<p class="text-red-text text-sm" role="alert">{error}</p>{/if}
</form>
