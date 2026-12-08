<script lang="ts">
  // The join landing (`/platform/join/<code>`, or `?invite=<inviteId>` from an invite email), shown
  // once signed in: name yourself, ask to join, then wait for an admin to approve you.
  import { onMount } from "svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import Wordmark from "../components/brand/Wordmark.svelte";
  import JoinForm from "../components/JoinForm.svelte";
  import MyFingerprint from "../components/MyFingerprint.svelte";
  import { api, auth } from "../lib/auth.svelte";
  import { createTeamsApi, type JoinResult, type JoinTarget, type PendingInvite } from "../lib/teams";

  let { target, onDone }: { target: JoinTarget | null; onDone: () => void } = $props();

  const teams = createTeamsApi(api);
  let invite = $state<PendingInvite | null>(null);
  let joined = $state<JoinResult | null>(null);
  let heading = $state<HTMLHeadingElement>();

  // An email invite names its team in the caller's own list; a code says nothing until it is used.
  onMount(() => {
    heading?.focus({ preventScroll: true });
    if (!target || !("inviteId" in target)) return;
    const id = target.inviteId;
    teams.list().then((l) => (invite = l.invites.find((i) => i.inviteId === id) ?? null)).catch(() => {});
  });
</script>

<div class="flex min-h-dvh flex-col">
  <header class="flex items-center justify-between px-4 pt-6 sm:px-8 lg:px-14 lg:pt-10">
    <a href={import.meta.env.BASE_URL} class="text-ink text-[17px] no-underline" aria-label="HaryX web"><Wordmark /></a>
    {#if auth.email}<span class="text-ink-3 text-sm">Signed in as {auth.email}</span>{/if}
  </header>

  <main id="content" class="flex max-w-3xl flex-1 flex-col justify-center gap-6 px-4 py-16 sm:px-8 lg:px-14">
    {#if !target}
      <h1 bind:this={heading} tabindex="-1" class="figure text-[clamp(2.25rem,5vw,4rem)] leading-[1] [overflow-wrap:anywhere] [text-wrap:balance] outline-none">This invite link is not complete</h1>
      <p class="text-ink-2 max-w-[34rem] text-lg">Check that the whole link was copied, or ask the team's admin for a new one.</p>
      <div><Button variant="outline" onclick={onDone}>Open HaryX web</Button></div>
    {:else if joined}
      <h1 bind:this={heading} tabindex="-1" class="figure text-[clamp(2.25rem,5vw,4rem)] leading-[1] [overflow-wrap:anywhere] [text-wrap:balance] outline-none">
        {joined.status === "active" ? `You joined ${joined.name}` : `Asked to join ${joined.name}`}
      </h1>
      {#if joined.status === "active"}
        <p class="text-ink-2 max-w-[34rem] text-lg">Accounts the team shares with you appear in the HaryX app on your Mac or PC after its next sync.</p>
      {:else}
        <p class="text-ink-2 max-w-[34rem] text-lg">An admin approves you next. They see your name and your key's fingerprint.</p>
        <MyFingerprint />
      {/if}
      <div><Button onclick={onDone}>Open Team</Button></div>
    {:else}
      <h1 bind:this={heading} tabindex="-1" class="figure text-[clamp(2.25rem,5vw,4rem)] leading-[1] [overflow-wrap:anywhere] [text-wrap:balance] outline-none">
        {invite ? `${invite.invitedBy} invited you to ${invite.teamName}` : "Join a HaryX team"}
      </h1>
      <p class="text-ink-2 max-w-[34rem] text-lg">
        A team's admins can share Claude accounts with its members. Shared accounts are end-to-end encrypted to your sync key and open only in the HaryX app or CLI, never on this page.
      </p>
      <JoinForm {target} onJoined={(r) => (joined = r)} onCancel={onDone} />
    {/if}
  </main>
</div>
