<script lang="ts">
  // One team, as an active member sees it: its members with role, status and fingerprint, and for
  // admins the approvals (first, as their own list), roles, invites, and a "Manage team" menu with
  // rename and delete. Fingerprints are recomputed here from
  // each member's recipient; a server value that differs is shown as an error, never trusted.
  // Shared accounts: admins see every one and who holds it, a member the ones they hold. Their
  // names come from share labels, opened with the team key while sync is unlocked; the names are
  // dropped when it locks, and the team key is never kept (lib/teams.ts teamLabels).
  import { onMount } from "svelte";
  import { holderNames, sharesHeldBy, type TeamDetail as WinTeam } from "@win/lib/team";
  import State from "./State.svelte";
  import TeamInvites from "./TeamInvites.svelte";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { api, auth } from "../lib/auth.svelte";
  import { ApiError } from "../lib/api";
  import { clock } from "../lib/clock.svelte";
  import { exactTime, lastSeen, validateName } from "../lib/machines";
  import { Notice } from "../lib/notice.svelte";
  import { syncLock } from "../lib/synclock";
  import {
    accountName,
    checkFingerprint,
    createTeamsApi,
    sharedAccounts,
    teamErrorMessage,
    teamLabels,
    type FingerprintCheck,
    type ShareLabel,
    type ShareRow,
    type TeamDetail,
    type TeamMember,
  } from "../lib/teams";

  let { teamId, onChanged, onLeft }: { teamId: string; onChanged: () => void; onLeft: () => void } = $props();

  type Pending = { kind: "approve" | "remove" | "leave" | "delete" | "promote" | "demote"; member?: TeamMember };

  const teams = createTeamsApi(api);
  let team = $state<TeamDetail | null>(null);
  let failed = $state(false);
  let prints = $state<Record<string, FingerprintCheck>>({});
  const mismatched = $derived(Object.values(prints).filter((c) => c.state === "mismatch").length);
  let confirming = $state<Pending | null>(null);
  let busy = $state(false);
  let actionError = $state("");
  let renaming = $state(false);
  let draft = $state("");
  let renameError = $state("");
  const notice = new Notice();

  const me = $derived(team?.members.find((m) => m.userId === auth.userId) ?? null);
  const isAdmin = $derived(team?.role === "admin");
  const mine = $derived(me ? prints[me.userId] : undefined);
  // The server refuses to let a team's last admin leave; say so before the dialog, not after it.
  const soleAdmin = $derived(isAdmin && team !== null && team.members.filter((m) => m.role === "admin" && m.status === "active").length === 1);
  // Admins see requests to join as their own short list above the members.
  const waiting = $derived(isAdmin ? (team?.members.filter((m) => m.status === "pending" && m.userId !== auth.userId) ?? []) : []);
  const listed = $derived(team?.members.filter((m) => !waiting.includes(m)) ?? []);

  let rows = $state.raw<ShareRow[]>([]);
  let labels = $state.raw<Map<string, ShareLabel>>(new Map());
  let names = $state<"locked" | "loading" | "ready" | "failed">("locked");
  const accounts = $derived(sharedAccounts(rows));
  // The team and its shares in the shape the Windows app's helpers read (`@win/lib/team`).
  const shaped = $derived<WinTeam | null>(
    team && {
      ...team,
      myUserId: auth.userId ?? null,
      invites: [],
      shares: accounts.map((a) => ({ ...a, email: labels.get(a.shareId)?.email ?? "", kind: labels.get(a.shareId)?.kind ?? "setup-token" })),
    },
  );
  const nameOf = (shareId: string) => accountName(labels.get(shareId), names === "ready");
  /** The names of the accounts `userId` holds; leaving, an admin keeps the ones they shared. */
  function heldNames(userId: string, leaving = false): string[] {
    if (!shaped) return [];
    return sharesHeldBy(shaped, userId)
      .filter((s) => !leaving || labels.get(s.shareId)?.sharedBy !== me?.label)
      .map((s) => nameOf(s.shareId));
  }

  // Names while sync is unlocked; none the moment it locks. Reloading the team reads them again.
  $effect(() => {
    const key = syncLock.key;
    const loaded = team;
    labels = new Map();
    names = "locked";
    if (syncLock.status !== "unlocked" || !key || !loaded) return;
    let live = true;
    names = "loading";
    teamLabels(teams, teamId, key).then(
      (m) => {
        if (live) [labels, names] = [m, "ready"];
      },
      () => {
        if (live) names = "failed";
      },
    );
    return () => {
      live = false;
    };
  });

  async function load() {
    failed = false;
    try {
      const [t, r] = await Promise.all([teams.get(teamId), teams.shares(teamId)]);
      const checks = await Promise.all(t.members.map(async (m) => [m.userId, await checkFingerprint(m)] as const));
      prints = Object.fromEntries(checks);
      rows = r;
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
      const done = { approve: "approved", remove: p.member?.status === "pending" ? "declined" : "removed", promote: "is now an admin", demote: "is now a member" } as const;
      notice.show(`${p.member?.label ?? "Member"} ${done[p.kind]}.`);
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
      notice.show(`Renamed to ${v.name}.`);
      onChanged();
    } catch (err) {
      renameError = teamErrorMessage(err, "Could not rename. Try again.");
    }
  }

  const blocked = (m: TeamMember) => prints[m.userId]?.state !== "ok";
  const blockedReason = (m: TeamMember) =>
    prints[m.userId]?.state === "mismatch" ? "Can't approve: the fingerprint doesn't match" : "Can't approve yet: they have no key published";

  const dialog = $derived.by(() => {
    const p = confirming;
    if (!p) return null;
    const who = p.member?.label ?? "";
    const name = team?.name ?? "this team";
    switch (p.kind) {
      case "approve":
        return { title: `Approve ${who}?`, body: `Ask ${who} to read you the fingerprint in their HaryX app's Team pane, by a channel you trust, and approve only if it matches the one below. Shared accounts are then encrypted to this key.`, action: "Approve", danger: false };
      case "promote":
        return { title: `Make ${who} an admin?`, body: "Admins can invite, approve and remove members, share accounts and delete the team.", action: "Make admin", danger: false };
      case "demote":
        return { title: `Make ${who} a member?`, body: "They keep the accounts shared with them but can no longer manage the team.", action: "Make member", danger: false };
      case "remove": {
        const going = p.member?.status === "active" ? heldNames(p.member.userId) : [];
        return { title: `Remove ${who} from ${name}?`, body: "Their shares are deleted from HaryX and the accounts leave their machines on the next sync. A token they already used could still be copied: rotate shared accounts from the HaryX app afterwards.", action: "Remove", danger: true, going, goingTitle: `Leaving ${who}'s machines` };
      }
      case "leave":
        return { title: `Leave ${name}?`, body: "Accounts the team shared with you leave your machines on their next sync. Rejoining needs a new invite.", action: "Leave", danger: true, going: heldNames(auth.userId ?? "", true), goingTitle: "Leaving your machines" };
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
    <span class="bg-red/12 text-red-text rounded px-1.5 py-0.5 text-xs font-semibold">Key mismatch</span>
    <details class="text-ink-3 mt-1 text-xs">
      <summary class="cursor-pointer select-none">Show fingerprints</summary>
      <p class="mt-1">HaryX says <span class="font-mono">{c.claimed}</span>; the key gives <span class="font-mono">{c.value}</span>.</p>
    </details>
  {:else}
    <span class="font-mono">{c.value}</span>
  {/if}
{/snippet}

{#if team === null && !failed}
  <State kind="loading" />
{:else if failed}
  <State kind="error" title="Could not load this team" onAction={load} />
{:else if team}
  <div class="grid gap-4 xl:gap-5">
    <section aria-labelledby="team-h" class="panel grid gap-4 p-6 sm:p-8">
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
          <h3 id="team-h" class="figure text-2xl">{team.name}</h3>
          {#if isAdmin}
            <DropdownMenu.Root>
              <DropdownMenu.Trigger>
                {#snippet child({ props })}
                  <Button {...props} variant="outline">Manage team <ChevronDown class="size-4" aria-hidden="true" /></Button>
                {/snippet}
              </DropdownMenu.Trigger>
              <DropdownMenu.Content align="end" class="w-48">
                <DropdownMenu.Item onSelect={() => { renaming = true; draft = team!.name; renameError = ""; }}>Rename team</DropdownMenu.Item>
                {#if me}<DropdownMenu.Item disabled={soleAdmin} onSelect={() => ask("leave")}>Leave team</DropdownMenu.Item>{/if}
                <DropdownMenu.Separator />
                <DropdownMenu.Item class="text-red-text data-highlighted:text-red-text" onSelect={() => ask("delete")}>Delete team…</DropdownMenu.Item>
              </DropdownMenu.Content>
            </DropdownMenu.Root>
          {:else if me}
            <Button variant="destructive-outline" onclick={() => ask("leave")}>Leave</Button>
          {/if}
        </div>
        {#if me && soleAdmin}<p class="text-ink-3 -mt-2 text-sm">You're the only admin, so you can't leave yet: make someone else admin first, or delete the team.</p>{/if}
      {/if}
      <p class="text-ink-2 text-sm">
        Your fingerprint:
        {#if mine?.state === "ok"}<span class="text-ink font-mono text-[15px]">{mine.value}</span>{:else if me}{@render print(me)}{:else}<span class="text-ink-3">not published yet; open HaryX on a signed-in Mac or PC to publish it</span>{/if}.
        Admins compare it with you before they approve you.
      </p>
      <p class="text-ink-2 text-sm" role="status">{notice.text}</p>
    </section>

    {#if mismatched > 0}
      <section class="border-red/40 bg-red/6 grid gap-1 rounded-xl border px-5 py-4 text-sm" role="alert">
        <p class="text-red-text font-semibold">{mismatched === 1 ? "One member's key" : `${mismatched} members' keys`} don't match the fingerprint HaryX published.</p>
        <p class="text-ink-2">Don't approve or share with them yet. Ask each to open HaryX on their Mac or PC so it publishes its key again, then compare fingerprints with them by a channel you trust.</p>
      </section>
    {/if}

    {#if waiting.length > 0}
      <section aria-labelledby="team-waiting-h" class="panel grid gap-3 px-6 pt-6 pb-2 sm:px-8">
        <h3 id="team-waiting-h" class="text-base font-semibold">Waiting for approval <span class="text-ink-3 ml-1 font-normal">{waiting.length}</span></h3>
        <p class="text-ink-2 max-w-[40rem] text-sm">Approve only after the person reads you the fingerprint from their HaryX app and it matches the one here.</p>
        <ul class="divide-rule divide-y">
          {#each waiting as m (m.userId)}
            <li class="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 py-4">
              <div class="grid min-w-0 flex-[1_1_18rem] gap-1">
                <p class="text-[17px] font-semibold break-words">{m.label}</p>
                <p class="text-sm">{@render print(m)}</p>
                <p class="text-ink-3 text-sm"><time datetime={m.joinedAt} title={exactTime(m.joinedAt)}>Asked {lastSeen(m.joinedAt, clock.now * 1000)}</time></p>
              </div>
              <div class="flex flex-wrap gap-2">
                <Button onclick={() => ask("approve", m)} disabled={blocked(m)}>Approve</Button>
                {#if blocked(m)}<span class="text-ink-2 self-center text-sm">{blockedReason(m)}</span>{/if}
                <Button variant="destructive-outline" onclick={() => ask("remove", m)}>Decline</Button>
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section aria-labelledby="team-members-h" class="panel grid gap-3 px-6 pt-6 pb-2 sm:px-8">
      <h3 id="team-members-h" class="text-base font-semibold">Members <span class="text-ink-3 ml-1 font-normal">{listed.length}</span></h3>
      <ul class="divide-rule divide-y">
        {#each listed as m (m.userId)}
          <li class="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 py-5">
            <div class="grid min-w-0 flex-[1_1_18rem] gap-1">
              <p class="flex flex-wrap items-baseline gap-x-3 text-[17px] font-semibold">
                <span class="break-words">{m.label}</span>
                {#if m.userId === auth.userId}<span class="text-ink-3 text-sm font-normal">You</span>{/if}
                <span class="text-ink-3 text-sm font-normal">{m.role === "admin" ? "Admin" : "Member"}</span>
                {#if m.status === "pending"}<span class="text-amber-text text-sm font-normal">Waiting for approval</span>{/if}
                {#if m.status === "active" && !m.hasKey}<span class="text-ink-3 text-sm font-normal">Can't receive shared accounts until an admin opens HaryX</span>{/if}
              </p>
              <p class="text-sm">{@render print(m)}</p>
              <p class="text-ink-3 text-sm"><time datetime={m.joinedAt} title={exactTime(m.joinedAt)}>{m.status === "pending" ? "Asked" : "Joined"} {lastSeen(m.joinedAt, clock.now * 1000)}</time></p>
            </div>
            {#if isAdmin && m.userId !== auth.userId}
              <div class="flex flex-wrap gap-2">
                {#if m.status === "pending"}
                  <Button onclick={() => ask("approve", m)} disabled={blocked(m)}>Approve</Button>
                {#if blocked(m)}<span class="text-ink-2 self-center text-sm">{blockedReason(m)}</span>{/if}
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

    <section aria-labelledby="team-shares-h" class="panel grid gap-3 px-6 pt-6 pb-2 sm:px-8">
      <h3 id="team-shares-h" class="text-base font-semibold">Shared accounts <span class="text-ink-3 ml-1 font-normal">{accounts.length}</span></h3>
      {#if accounts.length === 0}
        <p class="text-ink-3 max-w-[40rem] text-sm">{isAdmin ? "Nothing shared yet. Share a setup-token or API-key account from the HaryX app." : "Nothing is shared with you in this team yet."}</p>
      {:else}
        {#if names === "locked"}
          <p class="text-ink-2 max-w-[40rem] text-sm" role="status">Unlock sync to see which accounts these are.</p>
        {:else if names === "failed"}
          <p class="text-red-text max-w-[40rem] text-sm" role="alert">Could not read the account names. Reload the page to try again.</p>
        {/if}
        <ul class="divide-rule divide-y">
          {#each accounts as a (a.shareId)}
            {@const l = labels.get(a.shareId)}
            {@const s = shaped?.shares.find((x) => x.shareId === a.shareId)}
            <li class="grid gap-1 py-4">
              <p class={["text-[17px] font-semibold break-words", !l && "text-ink-2"]}>{nameOf(a.shareId)}</p>
              <p class="text-ink-3 text-sm break-words">
                {#if l}{l.kind === "api-key" ? "API key" : "Setup token"}{l.alias ? ` · ${l.email}` : ""} ·{/if}
                {#if isAdmin && shaped && s}{holderNames(shaped, s)}{:else if l}Shared with you by {l.sharedBy}{:else}Shared with you{/if}
              </p>
            </li>
          {/each}
        </ul>
      {/if}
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
      {#if "going" in dialog && dialog.going && dialog.going.length > 0}
        <div class="grid gap-1 text-sm">
          <p class="font-semibold">{dialog.goingTitle}</p>
          <ul class="text-ink-2 list-disc pl-5">
            {#each dialog.going as n, i (i)}<li class="break-words">{n}</li>{/each}
          </ul>
        </div>
      {/if}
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
