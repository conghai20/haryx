<script lang="ts">
  // A team's invites, for its admins: invite by email (HaryX mails the link when the server can
  // send mail) or make a link to send yourself; revoke either. A link's code is shown once, here.
  import CopyLink from "./CopyLink.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { api } from "../lib/auth.svelte";
  import { exactTime } from "../lib/machines";
  import { createTeamsApi, INVITE_DAYS, INVITE_USES, inviteRequest, teamErrorMessage, type NewInvite, type TeamInvite } from "../lib/teams";

  let { teamId, invites, onChanged }: { teamId: string; invites: TeamInvite[]; onChanged: () => void } = $props();

  const teams = createTeamsApi(api);
  let email = $state("");
  let days = $state<number>(INVITE_DAYS.fallback);
  let uses = $state<number>(INVITE_USES.fallback);
  let error = $state("");
  let busy = $state(false);
  let made = $state<NewInvite | null>(null);
  let revokeError = $state("");
  let open = $state(false);
  let revoking = $state<string | null>(null);

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const r = inviteRequest({ email, days: Number(days), uses: Number(uses) });
    if (!r.ok) { error = r.error; return; }
    busy = true;
    error = "";
    try {
      made = await teams.invite(teamId, r.body);
      email = "";
      open = false;
      onChanged();
    } catch (err) {
      error = teamErrorMessage(err, "Could not create the invite. Try again.");
    } finally {
      busy = false;
    }
  }

  async function revoke(i: TeamInvite) {
    revokeError = "";
    try {
      await teams.revokeInvite(teamId, i.inviteId);
      revoking = null;
      if (made?.inviteId === i.inviteId) made = null;
      onChanged();
    } catch (err) {
      revokeError = teamErrorMessage(err, "Could not revoke the invite. Try again.");
    }
  }
</script>

<section aria-labelledby="team-inv-h" class="grid gap-4">
  <div class="flex flex-wrap items-center justify-between gap-4">
    <h4 id="team-inv-h" class="text-lg font-semibold">Invites</h4>
    {#if !open}<Button variant="outline" onclick={() => { open = true; error = ""; }}>New invite</Button>{/if}
  </div>
  {#if open}
  <!-- novalidate: inviteRequest says what is wrong in the product's words, not the browser's. -->
  <form class="border-rule grid gap-3 border-t pt-5" onsubmit={create} novalidate>
    <label for="inv-email" class="text-sm font-medium">Email <span class="text-ink-3 font-normal">(leave empty for a link anyone with it can use)</span></label>
    <Input id="inv-email" type="email" class="max-w-sm" bind:value={email} autocomplete="off" />
    <div class="flex flex-wrap gap-6">
      <div class="grid gap-1">
        <label for="inv-days" class="text-sm font-medium">Expires after (days)</label>
        <Input id="inv-days" type="number" class="w-28" min={INVITE_DAYS.min} max={INVITE_DAYS.max} bind:value={days} />
      </div>
      {#if !email.trim()}
        <div class="grid gap-1">
          <label for="inv-uses" class="text-sm font-medium">Uses</label>
          <Input id="inv-uses" type="number" class="w-28" min={INVITE_USES.min} max={INVITE_USES.max} bind:value={uses} />
        </div>
      {/if}
    </div>
    {#if error}<p class="text-red-text text-sm" role="alert">{error}</p>{/if}
    <div class="flex gap-2">
      <Button type="submit" disabled={busy}>{busy ? "Creating…" : email.trim() ? "Send invite" : "Create link"}</Button>
      <Button variant="ghost" onclick={() => (open = false)} disabled={busy}>Cancel</Button>
    </div>
  </form>
  {/if}

  {#if made}
    <div class="grid gap-2" role="status">
      <p class="text-sm">
        {#if made.email && made.emailed}Invite sent to {made.email}. You can also send them this link:
        {:else if made.email}HaryX can't send mail right now, so send {made.email} this link yourself:
        {:else}Send this link to the people you invite. It is shown only now; joining with it needs your approval.{/if}
      </p>
      <CopyLink value={made.link} label="Invite link" />
    </div>
  {/if}

  {#if invites.length > 0}
    <ul class="border-rule border-b">
      {#each invites as i (i.inviteId)}
        <li class="border-rule flex flex-wrap items-center justify-between gap-4 border-t py-4">
          <p class="min-w-0 flex-[1_1_16rem] text-sm [overflow-wrap:anywhere]">
            <span class="font-medium">{i.email ?? "Link"}</span>
            <span class="text-ink-3">· {i.uses} of {i.maxUses} used · expires <time datetime={i.expiresAt}>{exactTime(i.expiresAt)}</time></span>
          </p>
          {#if revoking === i.inviteId}
            <div class="flex gap-2">
              <Button variant="ghost" onclick={() => (revoking = null)}>Keep it</Button>
              <Button variant="destructive" onclick={() => revoke(i)}>Revoke invite</Button>
            </div>
          {:else}
            <Button variant="destructive-outline" onclick={() => { revoking = i.inviteId; revokeError = ""; }} aria-label="Revoke the invite for {i.email ?? 'the link'}">Revoke</Button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if revokeError}<p class="text-red-text text-sm" role="alert">{revokeError}</p>{/if}
</section>
