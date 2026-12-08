<script lang="ts">
  // One team, as an active member sees it: its members with role, status and fingerprint, and for
  // admins the approvals, roles, invites, rename and delete. Fingerprints are recomputed here from
  // each member's recipient; a server value that differs is shown as an error, never trusted.
  import { onMount } from "svelte";
  import State from "./State.svelte";
  import TeamInvites from "./TeamInvites.svelte";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { api, auth } from "../lib/auth.svelte";
  import { ApiError } from "../lib/api";
  import { clock } from "../lib/clock.svelte";
  import { exactTime, lastSeen, validateName } from "../lib/machines";
  import { checkFingerprint, createTeamsApi, teamErrorMessage, type FingerprintCheck, type TeamDetail, type TeamMember } from "../lib/teams";

  let { teamId, onChanged, onLeft }: { teamId: string; onChanged: () => void; onLeft: () => void } = $props();

  type Pending = { kind: "approve" | "remove" | "leave" | "delete" | "promote" | "demote"; member?: TeamMember };

  const teams = createTeamsApi(api);
  let team = $state<TeamDetail | null>(null);
  let failed = $state(false);
  let prints = $state<Record<string, FingerprintCheck>>({});
  let confirming = $state<Pending | null>(null);
  let busy = $state(false);
  let actionError = $state("");
  let renaming = $state(false);
  let draft = $state("");
  let renameError = $state("");

  const me = $derived(team?.members.find((m) => m.userId === auth.userId) ?? null);
  const isAdmin = $derived(team?.role === "admin");
  const mine = $derived(me ? prints[me.userId] : undefined);
  // The server refuses to let a team's last admin leave; say so before the dialog, not after it.
  const soleAdmin = $derived(isAdmin && team !== null && team.members.filter((m) => m.role === "admin" && m.status === "active").length === 1);

  async function load() {
    failed = false;
    try {
      const t = await teams.get(teamId);
      const checks = await Promise.all(t.members.map(async (m) => [m.userId, await checkFingerprint(m)] as const));
      prints = Object.fromEntries(checks);
      team = t;
    } catch (e) {
      if (e instanceof ApiError && e.kind === "unauthorized") return;
      if (e instanceof ApiError && (e.kind === "not_found" || e.kind === "forbidden")) { onLeft(); return; }
      failed = true;
    }
  }
  onMount(load);

  function ask(kind: Pending["kind"], member?: TeamMember) {
    confirming = { kind, member };
    actionError = "";
  }

  async function run() {
    const p = confirming!;
    const uid = p.member?.userId ?? "";
    busy = true;
    actionError = "";
    try {
      if (p.kind === "approve") await teams.approve(teamId, uid);
      else if (p.kind === "promote") await teams.setRole(teamId, uid, "admin");
      else if (p.kind === "demote") await teams.setRole(teamId, uid, "member");
      else if (p.kind === "remove") await teams.removeMember(teamId, uid);
      else if (p.kind === "leave") await teams.removeMember(teamId, auth.userId ?? "");
      else await teams.remove(teamId);
      confirming = null;
      if (p.kind === "leave" || p.kind === "delete") { onLeft(); return; }
      await load();
      onChanged();
    } catch (e) {
      actionError = teamErrorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function rename(e: SubmitEvent) {
    e.preventDefault();
    const v = validateName(draft);
    if (!v.ok) { renameError = v.error; return; }
    try {
      await teams.rename(teamId, v.name);
      team = { ...team!, name: v.name };
      renaming = false;
      onChanged();
    } catch (err) {
      renameError = teamErrorMessage(err, "Could not rename. Try again.");
    }
  }

  const blockedReason = (m: TeamMember) => {
    const c = prints[m.userId];
    if (c?.state === "ok") return null;
    return c?.state === "mismatch" ? "Can't approve: the fingerprint doesn't match" : "Can't approve yet: they have no key published";
  };

  const dialog = $derived.by(() => {
    const p = confirming;
    if (!p) return null;
    const who = p.member?.label ?? "";
    const name = team?.name ?? "this team";
    switch (p.kind) {
      case "approve":
        return { title: `Approve ${who}?`, body: `Ask ${who} to read you their fingerprint by a channel you trust, in person or on a call. They see it in this Team section, the HaryX app's Team pane or with "haryx team". Approve only if it matches the one below: shared accounts are then encrypted to this key.`, action: "Approve", danger: false };
      case "promote":
        return { title: `Make ${who} an admin?`, body: "Admins can invite, approve and remove members, share accounts and delete the team.", action: "Make admin", danger: false };
      case "demote":
        return { title: `Make ${who} a member?`, body: "They keep the accounts shared with them but can no longer manage the team.", action: "Make member", danger: false };
      case "remove":
        return { title: `Remove ${who} from ${name}?`, body: "Their shares are deleted from HaryX and the accounts leave their machines on the next sync. A token they already used could still be copied: rotate shared accounts from the HaryX app afterwards.", action: "Remove", danger: true };
      case "leave":
        return { title: `Leave ${name}?`, body: "Accounts the team shared with you leave your machines on their next sync. Rejoining needs a new invite.", action: "Leave", danger: true };
      default:
        return { title: `Delete ${name}?`, body: "Every member, invite and share of the team is deleted, and shared accounts leave members' machines on their next sync. This can't be undone.", action: "Delete team", danger: true };
    }
  });
</script>

{#snippet print(m: TeamMember)}
  {@const c = prints[m.userId]}
  {#if !c || c.state === "missing"}
    <span class="text-ink-3">no key published yet</span>
  {:else if c.state === "mismatch"}
    <span class="text-red-text">Fingerprint mismatch: the server says <span class="font-mono">{c.claimed}</span>, the key gives <span class="font-mono">{c.value}</span>. Don't approve or share until this is explained.</span>
  {:else}
    <span class="font-mono {m.status === 'pending' ? 'text-ink text-[15px]' : 'text-ink-3'}">{c.value}</span>
  {/if}
{/snippet}

{#if team === null && !failed}
  <State kind="loading" />
{:else if failed}
  <State kind="error" title="Could not load this team" onAction={load} />
{:else if team}
  <div class="grid gap-10">
    <section aria-labelledby="team-h" class="border-rule grid gap-4 border-t pt-6">
      {#if renaming}
        <form class="flex flex-wrap gap-2" onsubmit={rename}>
          <label class="sr-only" for="team-rename">Team name</label>
          <!-- svelte-ignore a11y_autofocus -->
          <Input id="team-rename" type="text" class="max-w-xs" bind:value={draft} maxlength={64} autofocus />
          <Button type="submit">Save</Button>
          <Button variant="ghost" onclick={() => (renaming = false)}>Cancel</Button>
        </form>
        {#if renameError}<p class="text-red-text text-sm" role="alert">{renameError}</p>{/if}
      {:else}
        <div class="flex flex-wrap items-center justify-between gap-4">
          <h3 id="team-h" class="min-w-0 text-2xl font-semibold [overflow-wrap:anywhere] [text-wrap:balance]">{team.name}</h3>
          <div class="flex flex-wrap gap-2">
            {#if isAdmin}
              <Button variant="ghost" onclick={() => { renaming = true; draft = team!.name; renameError = ""; }}>Rename</Button>
              <Button variant="destructive-outline" onclick={() => ask("delete")}>Delete team</Button>
            {/if}
            {#if me}<Button variant="destructive-outline" onclick={() => ask("leave")} disabled={soleAdmin} aria-describedby={soleAdmin ? "team-sole-admin" : undefined}>Leave</Button>{/if}
          </div>
        </div>
        {#if me && soleAdmin}<p id="team-sole-admin" class="text-ink-3 -mt-2 text-sm">You're the only admin, so you can't leave yet: make someone else admin first, or delete the team.</p>{/if}
      {/if}
      <p class="text-ink-2 text-sm">
        Your fingerprint:
        {#if mine?.state === "ok"}<span class="text-ink font-mono text-[15px]">{mine.value}</span>{:else if me}{@render print(me)}{:else}<span class="text-ink-3">not shown</span>{/if}.
        Admins compare it with you before they approve you.
      </p>
    </section>

    <section aria-labelledby="team-members-h" class="grid gap-3">
      <h4 id="team-members-h" class="text-lg font-semibold">Members <span class="text-ink-3 ml-1 font-normal">{team.members.length}</span></h4>
      <ul class="border-rule border-b">
        {#each team.members as m (m.userId)}
          <li class="border-rule flex flex-wrap items-center justify-between gap-x-6 gap-y-3 border-t py-5">
            <div class="grid min-w-0 flex-[1_1_18rem] gap-1">
              <p class="flex flex-wrap items-baseline gap-x-3 text-[17px] font-semibold">
                <span class="min-w-0 [overflow-wrap:anywhere]">{m.label}</span>
                {#if m.userId === auth.userId}<span class="text-ink-3 text-sm font-normal">You</span>{/if}
                <span class="text-ink-3 text-sm font-normal">{m.role === "admin" ? "Admin" : "Member"}</span>
                {#if m.status === "pending"}<span class="text-ink-2 text-sm font-medium">Waiting for approval</span>{/if}
                {#if m.status === "active" && !m.hasKey}<span class="text-ink-3 text-sm font-normal">Can't receive shared accounts until an admin opens HaryX</span>{/if}
              </p>
              <p class="text-sm">{@render print(m)}</p>
              <p class="text-ink-3 text-sm"><time datetime={m.joinedAt} title={exactTime(m.joinedAt)}>{m.status === "pending" ? "Asked" : "Joined"} {lastSeen(m.joinedAt, clock.now * 1000)}</time></p>
            </div>
            {#if isAdmin && m.userId !== auth.userId}
              <div class="flex flex-wrap gap-2">
                {#if m.status === "pending"}
                  {@const reason = blockedReason(m)}
                  {#if reason}<span class="text-ink-2 self-center text-sm">{reason}</span>{:else}<Button onclick={() => ask("approve", m)}>Approve</Button>{/if}
                {:else if m.role === "member"}
                  <Button variant="ghost" onclick={() => ask("promote", m)}>Make admin</Button>
                {:else}
                  <Button variant="ghost" onclick={() => ask("demote", m)}>Make member</Button>
                {/if}
                <Button variant="destructive-outline" onclick={() => ask("remove", m)}>{m.status === "pending" ? "Decline" : "Remove"}</Button>
              </div>
            {:else if isAdmin && m.role === "admin"}
              <Button variant="ghost" onclick={() => ask("demote", m)}>Make member</Button>
            {/if}
          </li>
        {/each}
      </ul>
    </section>

    {#if isAdmin}
      <TeamInvites {teamId} invites={team.invites ?? []} onChanged={load} />
    {/if}
  </div>
{/if}

<AlertDialog.Root open={confirming !== null} onOpenChange={(open) => { if (!open && !busy) confirming = null; }}>
  <AlertDialog.Content>
    {#if confirming && dialog}
      <AlertDialog.Header>
        <AlertDialog.Title class="[overflow-wrap:anywhere]">{dialog.title}</AlertDialog.Title>
        <AlertDialog.Description class="[overflow-wrap:anywhere]">{dialog.body}</AlertDialog.Description>
      </AlertDialog.Header>
      {#if confirming.kind === "approve" && confirming.member}
        {@const c = prints[confirming.member.userId]}
        <p class="text-center font-mono text-2xl tracking-wide" aria-label="Fingerprint">{c?.state === "ok" ? c.value : "—"}</p>
      {/if}
      {#if actionError}<p class="text-red-text text-sm" role="alert">{actionError}</p>{/if}
      <AlertDialog.Footer>
        <AlertDialog.Cancel disabled={busy}>Cancel</AlertDialog.Cancel>
        <Button variant={dialog.danger ? "destructive" : "default"} onclick={run} disabled={busy}>{busy ? "Working…" : dialog.action}</Button>
      </AlertDialog.Footer>
    {/if}
  </AlertDialog.Content>
</AlertDialog.Root>
