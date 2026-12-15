<script lang="ts">
  // Profiles over unlocked data: names from the encrypted `profiles` index, files from
  // `GET /api/v1/profiles`. A download is opened here and saved as the file `haryx sync profile
  // pull` would import (`<name>.haryx-profile`).
  import { onMount, untrack } from "svelte";
  import ProfileUpload from "./ProfileUpload.svelte";
  import State from "./State.svelte";
  import CommandField from "./CommandField.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { api } from "../lib/auth.svelte";
  import { ApiError } from "../lib/api";
  import { syncLock } from "../lib/synclock";
  import { downloadProfile, fileName, joinProfiles, ProfileError, size, type ProfileItem, type ServerProfile } from "../lib/profiles";
  import { exactTime } from "../lib/machines";
  import type { Synced } from "../lib/synced";

  let { synced }: { synced: Synced } = $props();

  let items = $state.raw<ProfileItem[] | null>(null);
  let unnamed = $state(0);
  let failed = $state(false);
  let noKey = $state(false);
  let busy = $state<string | null>(null);
  let errors = $state<Record<string, string>>({});

  async function load() {
    failed = false;
    items = null;
    const key = syncLock.key;
    // No key here (locked again, or the gate opened without one): say so instead of loading forever.
    noKey = !key;
    if (!key) return;
    try {
      const server = await api<ServerProfile[]>("/profiles");
      const joined = await joinProfiles(key, synced.profiles, server);
      items = joined.items;
      unnamed = joined.unnamed;
    } catch (e) {
      if (!(e instanceof ApiError && e.kind === "unauthorized")) failed = true;
    }
  }
  onMount(load);
  // An upload refreshes the rows, and so the decoded index: read the list again.
  let first = true;
  $effect(() => {
    void synced.profiles;
    if (first) first = false;
    else untrack(load);
  });
  let uploaded = $state("");
  const taken = $derived((items ?? []).map((p) => p.name));

  async function download(p: ProfileItem) {
    const key = syncLock.key;
    if (!key) return;
    busy = p.objectKey;
    errors = { ...errors, [p.objectKey]: "" };
    try {
      const { url: signed } = await api<{ url: string }>(`/profiles/${p.objectKey}/url`);
      const url = URL.createObjectURL(await downloadProfile(key, p.name, signed));
      const a = Object.assign(document.createElement("a"), { href: url, download: fileName(p.name) });
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      const message =
        e instanceof ProfileError ? e.message
        : e instanceof ApiError && e.kind === "not_found" ? "This file is no longer on the server."
        : "Could not download this profile. Try again.";
      errors = { ...errors, [p.objectKey]: message };
    } finally {
      busy = null;
    }
  }
</script>

{#if noKey}
  <State kind="error" title="Unlock to see your profiles" detail="Profiles open with the same sync passphrase as your accounts." onAction={load} actionLabel="Try again" />
{:else if items === null && !failed}
  <State kind="loading" />
{:else if failed}
  <State kind="error" title="Could not load your profiles" onAction={load} />
{:else if items!.length === 0}
  <State kind="empty" title="No synced profiles" detail="Upload one below, from the HaryX app, or from a terminal. Up to 3 are kept.">
    <CommandField command="haryx sync profile push NAME" />
  </State>
  <ProfileUpload {taken} onUploaded={(n) => (uploaded = n)} />
{:else}
  <ul class="panel divide-rule grid max-w-5xl divide-y px-6 sm:px-8">
    {#each items! as p (p.objectKey)}
      <li class="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 py-5">
        <div class="grid min-w-0 flex-[1_1_16rem] gap-1">
          <p class="text-[15px] font-semibold break-words">{p.name}</p>
          <p class="text-ink-3 text-sm">{size(p.bytes)} · uploaded <time datetime={new Date(p.pushedAt * 1000).toISOString()}>{exactTime(new Date(p.pushedAt * 1000).toISOString())}</time></p>
          {#if p.storedBytes === null}<p class="text-red-text text-sm">The file is missing on the server.</p>{/if}
          {#if errors[p.objectKey]}<p class="text-red-text text-sm" role="alert">{errors[p.objectKey]}</p>{/if}
        </div>
        <Button variant="outline" onclick={() => download(p)} disabled={busy !== null || p.storedBytes === null}>{busy === p.objectKey ? "Downloading…" : "Download"}</Button>
      </li>
    {/each}
  </ul>
  <div class="panel mt-4 grid max-w-5xl gap-3 p-6 sm:px-8 xl:mt-5">
    <p class="text-ink-2">Import a download on a Mac or PC. Secrets were redacted and history left out when it was uploaded.</p>
    <CommandField command="haryx ai profile import ACCOUNT FILE.haryx-profile" />
  </div>
  <ProfileUpload {taken} onUploaded={(n) => (uploaded = n)} />
{/if}
{#if uploaded}
  <p class="text-ink-2 mt-4 text-sm" role="status">Uploaded '{uploaded}'. Your other machines see it on their next sync.</p>
{/if}
{#if items && unnamed > 0}
  <p class="text-ink-3 mt-6 max-w-2xl text-sm">{unnamed} stored {unnamed === 1 ? "file is" : "files are"} not named in your encrypted profile list, so {unnamed === 1 ? "it" : "they"} cannot be opened here.</p>
{/if}
