<script lang="ts">
  // A team's invites, for its admins: the open invites, then "Invite people", which opens the form
  // to invite by email (HaryX mails the link when the server can send mail) or make a link to send
  // yourself. Revoking asks first. A link's code is shown once, here.
  import CopyLink from "./CopyLink.svelte";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { api } from "../lib/auth.svelte";
  import { exactTime } from "../lib/machines";
  import { Notice } from "../lib/notice.svelte";
  import {
    createTeamsApi,
    INVITE_DAY_PRESETS,
    INVITE_DAYS,
    INVITE_USE_PRESETS,
    INVITE_USES,
    inviteRequest,
    teamErrorMessage,
    type NewInvite,
    type TeamInvite,
  } from "../lib/teams";

  let { teamId, invites, onChanged }: { teamId: string; invites: TeamInvite[]; onChanged: () => void } = $props();

  const teams = createTeamsApi(api);
  const notice = new Notice();
  let open = $state(false);
  let email = $state("");
  let days = $state(String(INVITE_DAYS.fallback));
  let uses = $state(String(INVITE_USES.fallback));
  let error = $state("");
  let busy = $state(false);
  let made = $state<NewInvite | null>(null);
  let revoking = $state<TeamInvite | null>(null);
  let revokeError = $state("");

  const dayLabel = (d: number) => (d === 1 ? "1 day" : `${d} days`);
  const useLabel = (u: number) => (u === 1 ? "1 person" : `Up to ${u} people`);
  const inviteName = (i: TeamInvite) => i.email ?? "this link";

  function close() {
    open = false;
    error = "";
  }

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

  async function revoke() {
    const i = revoking!;
    busy = true;
    revokeError = "";
    try {
      await teams.revokeInvite(teamId, i.inviteId);
      if (made?.inviteId === i.inviteId) made = null;
      revoking = null;
      notice.show(i.email ? `Invite for ${i.email} revoked.` : "Invite link revoked.");
      onChanged();
    } catch (err) {
      revokeError = teamErrorMessage(err, "Could not revoke the invite. Try again.");
    } finally {
      busy = false;
    }
  }
</script>

<section aria-labelledby="team-inv-h" class="panel grid gap-3 px-6 pt-6 pb-4 sm:px-8">
  <div class="flex flex-wrap items-center justify-between gap-4">
    <h3 id="team-inv-h" class="text-lg font-semibold">Invites {#if invites.length > 0}<span class="text-ink-3 ml-1 font-normal">{invites.length}</span>{/if}</h3>
    {#if !open}<Button variant="outline" onclick={() => { open = true; error = ""; }} aria-expanded="false" aria-controls="team-invite-form">Invite people</Button>{/if}
  </div>

  {#if open}
    <!-- novalidate: inviteRequest says what is wrong in the product's words, not the browser's. -->
    <form id="team-invite-form" class="border-rule grid gap-4 border-t py-5" onsubmit={create} novalidate>
      <div class="grid gap-1.5">
        <label for="inv-email" class="text-sm font-medium">Email <span class="text-ink-3 font-normal">(leave empty for a link anyone with it can use)</span></label>
        <!-- svelte-ignore a11y_autofocus -->
        <Input id="inv-email" type="email" class="max-w-sm" bind:value={email} autocomplete="off" autofocus />
      </div>
      <div class="flex flex-wrap gap-6">
        <div class="grid gap-1.5">
          <span id="inv-days-label" class="text-sm font-medium">Expires after</span>
          <Select.Root type="single" bind:value={days}>
            <Select.Trigger class="min-w-36" aria-labelledby="inv-days-label">{dayLabel(Number(days))}</Select.Trigger>
            <Select.Content>
              {#each INVITE_DAY_PRESETS as d (d)}<Select.Item value={String(d)} label={dayLabel(d)}>{dayLabel(d)}</Select.Item>{/each}
            </Select.Content>
          </Select.Root>
        </div>
        {#if !email.trim()}
          <div class="grid gap-1.5">
            <span id="inv-uses-label" class="text-sm font-medium">Who can join with it</span>
            <Select.Root type="single" bind:value={uses}>
              <Select.Trigger class="min-w-40" aria-labelledby="inv-uses-label">{useLabel(Number(uses))}</Select.Trigger>
              <Select.Content>
                {#each INVITE_USE_PRESETS as u (u)}<Select.Item value={String(u)} label={useLabel(u)}>{useLabel(u)}</Select.Item>{/each}
              </Select.Content>
            </Select.Root>
          </div>
        {/if}
      </div>
      <p class="text-ink-3 text-sm">Everyone who joins waits for an admin's approval.</p>
      {#if error}<p class="text-red-text text-sm" role="alert">{error}</p>{/if}
      <div class="flex gap-2">
        <Button type="submit" disabled={busy}>{busy ? "Creating…" : email.trim() ? "Send invite" : "Create link"}</Button>
        <Button variant="ghost" onclick={close} disabled={busy}>Cancel</Button>
      </div>
    </form>
  {/if}

  {#if made}
    <div class="border-rule grid gap-2 border-t pt-4" role="status">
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
          <p class="text-sm">
            <span class="font-medium">{i.email ?? "Link"}</span>
            <span class="text-ink-3">· {i.uses} of {i.maxUses} used · expires <time datetime={i.expiresAt}>{exactTime(i.expiresAt)}</time></span>
          </p>
          <Button variant="destructive-outline" size="sm" onclick={() => { revoking = i; revokeError = ""; }}>Revoke</Button>
        </li>
      {/each}
    </ul>
  {:else if !open}
    <p class="text-ink-3 border-rule border-t py-4 text-sm">No open invites.</p>
  {/if}
  <p class="text-ink-2 text-sm" role="status">{notice.text}</p>
</section>

<AlertDialog.Root open={revoking !== null} onOpenChange={(o) => { if (!o && !busy) revoking = null; }}>
  <AlertDialog.Content>
    {#if revoking}
      <AlertDialog.Header>
        <AlertDialog.Title>Revoke {inviteName(revoking)}?</AlertDialog.Title>
        <AlertDialog.Description>The {revoking.email ? "invite" : "link"} stops working at once. People who already joined stay in the team.</AlertDialog.Description>
      </AlertDialog.Header>
      {#if revokeError}<p class="text-red-text text-sm" role="alert">{revokeError}</p>{/if}
      <AlertDialog.Footer>
        <AlertDialog.Cancel disabled={busy}>Cancel</AlertDialog.Cancel>
        <Button variant="destructive" onclick={revoke} disabled={busy}>{busy ? "Working…" : "Revoke"}</Button>
      </AlertDialog.Footer>
    {/if}
  </AlertDialog.Content>
</AlertDialog.Root>
