<script lang="ts">
  // Teams: the ones you're in, email invites waiting for you, a new team, and the selected team's
  // members, invites and shared accounts. Sharing an account is done in the HaryX app or CLI,
  // which hold the tokens.
  import { onMount } from "svelte";
  import State from "../components/State.svelte";
  import JoinForm from "../components/JoinForm.svelte";
  import MyFingerprint from "../components/MyFingerprint.svelte";
  import TeamPanel from "../components/TeamPanel.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { api } from "../lib/auth.svelte";
  import { vault } from "../lib/vault.svelte";
  import { ApiError } from "../lib/api";
  import { exactTime } from "../lib/machines";
  import { validateName } from "../lib/machines";
  import { createTeamsApi, teamErrorMessage, type TeamList } from "../lib/teams";

  const teams = createTeamsApi(api);
  let list = $state<TeamList | null>(null);
  let failed = $state<"error" | "consent" | null>(null);
  let selected = $state<string | null>(null);
  let accepting = $state<string | null>(null);
  let creating = $state(false);
  let newName = $state("");
  let newLabel = $state("");
  let createError = $state("");
  let busy = $state(false);

  async function load() {
    failed = null;
    try {
      list = await teams.list();
      if (!list.teams.some((t) => t.teamId === selected)) selected = list.teams[0]?.teamId ?? null;
    } catch (e) {
      if (e instanceof ApiError && e.kind === "unauthorized") return;
      failed = e instanceof ApiError && e.kind === "consent_required" ? "consent" : "error";
    }
  }
  onMount(load);

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const name = validateName(newName);
    if (!name.ok) { createError = `Team name: ${name.error}`; return; }
    const label = validateName(newLabel);
    if (!label.ok) { createError = `Your name: ${label.error}`; return; }
    busy = true;
    createError = "";
    try {
      const t = await teams.create(name.name, label.name);
      creating = false;
      newName = newLabel = "";
      selected = t.teamId;
      await load();
    } catch (err) {
      createError = teamErrorMessage(err, "Could not create the team. Try again.");
    } finally {
      busy = false;
    }
  }

  function onLeft() {
    selected = null;
    void load();
  }
</script>

{#if list === null && !failed}
  <State kind="loading" />
{:else if failed === "consent" && vault.state === "syncOff"}
  <p class="panel text-ink-2 max-w-xl p-6" role="status">
    Teams use your sync key, so they need Sync, which is off. Turn it on in the <a href="#privacy" class="text-live-text font-medium">Privacy center</a>.
  </p>
{:else if failed === "consent"}
  <State kind="consentMissing" detail="Teams use your sync key, so they need Sync allowed in the Privacy center." onAction={() => (location.hash = "#privacy")} />
{:else if failed}
  <State kind="error" title="Could not load your teams" onAction={load} />
{:else if list}
  <div class="grid max-w-5xl gap-4 xl:gap-5">
    <p class="text-ink-2 max-w-[44rem] px-1 text-sm">
      A team's admins share Claude accounts with its members, end-to-end encrypted to each member's sync key. Share and unshare accounts from the HaryX app or with <code class="font-mono text-[13px]">haryx team share</code>; this page manages members and invites and shows which accounts are shared. It reads their names with your sync key and never handles tokens.
    </p>

    {#if list.invites.length > 0}
      <section aria-labelledby="team-invites-h" class="panel border-live/30 grid gap-3 px-6 pt-6 pb-2 sm:px-8">
        <h3 id="team-invites-h" class="text-base font-semibold">Invites for you</h3>
        <ul class="divide-rule divide-y">
          {#each list.invites as i (i.inviteId)}
            <li class="grid gap-4 py-5">
              <div class="flex flex-wrap items-center justify-between gap-4">
                <p class="min-w-0 flex-1 [overflow-wrap:anywhere]"><span class="font-semibold">{i.teamName}</span> <span class="text-ink-3 text-sm">from {i.invitedBy} · expires <time datetime={i.expiresAt}>{exactTime(i.expiresAt)}</time></span></p>
                {#if accepting !== i.inviteId}<Button onclick={() => (accepting = i.inviteId)}>Accept</Button>{/if}
              </div>
              {#if accepting === i.inviteId}
                <JoinForm target={{ inviteId: i.inviteId }} onCancel={() => (accepting = null)} onJoined={(r) => { accepting = null; selected = r.teamId; void load(); }} />
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section aria-labelledby="team-list-h" class="panel grid gap-4 p-6 sm:p-8">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <h3 id="team-list-h" class="text-base font-semibold">Your teams</h3>
        {#if !creating}<Button variant="outline" onclick={() => { creating = true; createError = ""; }}>New team</Button>{/if}
      </div>
      {#if creating}
        <form class="bg-secondary grid max-w-xl gap-3 rounded-2xl p-5" onsubmit={create}>
          <label for="team-new-name" class="text-sm font-medium">Team name</label>
          <Input id="team-new-name" type="text" class="max-w-xs" bind:value={newName} maxlength={64} />
          <label for="team-new-label" class="text-sm font-medium">Your name in the team</label>
          <Input id="team-new-label" type="text" class="max-w-xs" bind:value={newLabel} maxlength={64} autocomplete="nickname" />
          {#if createError}<p class="text-red-text text-sm" role="alert">{createError}</p>{/if}
          <div class="flex gap-2">
            <Button type="submit" disabled={busy}>{busy ? "Creating…" : "Create team"}</Button>
            <Button variant="ghost" onclick={() => (creating = false)} disabled={busy}>Cancel</Button>
          </div>
        </form>
      {/if}
      {#if list.teams.length === 0}
        <p class="text-ink-3">You are not in a team. Create one, or open an invite link from a team's admin.</p>
      {:else}
        <ul class="flex flex-wrap gap-2" aria-label="Teams">
          {#each list.teams as t (t.teamId)}
            <li>
              <button
                class="h-9 rounded-lg border px-3.5 text-left text-sm font-medium transition-colors {t.teamId === selected ? 'bg-ink text-background border-ink' : 'border-rule text-ink-2 hover:text-ink hover:border-rule-strong'}"
                aria-pressed={t.teamId === selected}
                onclick={() => (selected = t.teamId)}
              >
                {t.name}
                <span class="ml-1 font-normal opacity-70">{t.status === "pending" ? "waiting for approval" : `${t.role === "admin" ? "Admin" : "Member"} · ${t.memberCount}`}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if selected}
      {@const summary = list.teams.find((t) => t.teamId === selected)}
      {#if summary?.status === "pending"}
        <section aria-label="Waiting to join {summary.name}" class="panel grid gap-4 p-6 sm:p-8">
          <p class="text-ink-2 [overflow-wrap:anywhere]">You asked to join {summary.name}. The team's members show here once an admin approves you.</p>
          <MyFingerprint />
        </section>
      {:else}
        {#key selected}<TeamPanel teamId={selected} onChanged={load} {onLeft} />{/key}
      {/if}
    {/if}
  </div>
{/if}
