<script lang="ts">
  // The selected team in the Team pane: members (approve, role, remove), invites, shared accounts
  // and the team itself (rename, leave, delete). Mirrors macOS TeamSections.
  import { ask, message } from "@tauri-apps/plugin-dialog";
  import { store } from "../lib/store.svelte";
  import {
    REMOVE_ROTATE_TITLE,
    checkFingerprint,
    holderNames,
    isLastAdmin,
    removeRotateMessage,
    sharesHeldBy,
    type InviteCreated,
    type TeamMember,
    type TeamShare,
  } from "../lib/team";
  import { teams, type Outcome } from "../lib/team.svelte";

  let detail = $derived(teams.detail!);
  let admin = $derived(teams.isAdmin);
  let myId = $derived(teams.me?.userId ?? null);
  // The server refuses to let a team's last admin leave; say so before the dialog, not after it.
  let soleAdmin = $derived(myId !== null && isLastAdmin(detail, myId));
  let checks = $state<Record<string, { shown: string | null; matches: boolean }>>({});
  let inviteEmail = $state("");
  let created = $state<InviteCreated | null>(null);
  let renaming = $state<string | null>(null);

  // The fingerprint each member shows, computed from their key: a stored value that differs blocks
  // Approve (someone swapped the key).
  $effect(() => {
    const members = detail.members;
    void Promise.all(members.map(async (m) => [m.userId, await checkFingerprint(m)] as const)).then((pairs) => {
      checks = Object.fromEntries(pairs);
    });
  });

  function ok<T>(r: Outcome<T>): r is { ok: true; value: T } {
    if (!r.ok) store.flash(r.error, true);
    return r.ok;
  }

  const confirm = (text: string, title: string, okLabel: string) =>
    ask(text, { title, kind: "warning", okLabel, cancelLabel: "Cancel" });

  async function approve(m: TeamMember) {
    const shown = checks[m.userId]?.shown ?? m.fingerprint ?? "unknown";
    const text = `Fingerprint: ${shown}\n\nApprove only if ${m.label} tells you the same code, in person or on a call.`;
    if (await confirm(text, `Approve ${m.label}?`, "Approve")) ok(await teams.approve(m.userId));
  }

  async function remove(m: TeamMember) {
    const held = sharesHeldBy(detail, m.userId).length > 0;
    const text = `${m.label} loses the team's shared accounts on their next sync.`;
    if (!(await confirm(text, `Remove ${m.label}?`, "Remove"))) return;
    if (ok(await teams.remove(m.userId)) && held) {
      await message(removeRotateMessage(m.label), { title: REMOVE_ROTATE_TITLE, kind: "warning", okLabel: "OK" });
    }
  }

  async function invite(email: string | null) {
    created = null;
    const r = await teams.invite(email);
    if (ok(r)) {
      created = r.value;
      inviteEmail = "";
    }
  }

  async function revoke(inviteId: string) {
    if (await confirm("The code or link stops working.", "Revoke this invite?", "Revoke")) ok(await teams.revokeInvite(inviteId));
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      store.flash("Copied");
    } catch (e) {
      store.flash(String(e), true);
    }
  }

  async function unshare(s: TeamShare) {
    const text = "Members lose it on their next sync. They may have copied the token, so rotate it too if that matters.";
    if (await confirm(text, `Unshare ${s.email}?`, "Unshare")) ok(await teams.unshare(s.email));
  }

  async function rotate(s: TeamShare) {
    const text =
      "Sends the token this PC has now to everyone who holds the account. First make a new setup token or API key, put it on the account here, and revoke the old one at Anthropic.";
    if (await confirm(text, `Rotate ${s.email}?`, "Rotate")) ok(await teams.rotate(s.email));
  }

  async function rename(e: SubmitEvent) {
    e.preventDefault();
    const name = renaming?.trim();
    if (!name) return;
    if (ok(await teams.rename(name))) renaming = null;
  }

  async function leave() {
    const text = "Accounts shared with you in this team are removed from your machines on their next sync.";
    if (await confirm(text, `Leave ${detail.name}?`, "Leave")) ok(await teams.leave());
  }

  async function deleteTeam() {
    const text =
      "Removes every member, invite and share. Members lose the shared accounts on their next sync. This can't be undone.";
    if (await confirm(text, `Delete ${detail.name}?`, "Delete team")) ok(await teams.delete());
  }

  function expires(iso: string | null): string {
    if (!iso) return "";
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? "" : `expires ${d.toLocaleDateString()}`;
  }
</script>

<section class="settings-section" aria-labelledby="members-title">
  <div class="settings-head"><h2 id="members-title">Members</h2></div>
  {#if admin}
    <p class="caption secondary">Approve someone only when the fingerprint they tell you matches the one shown here.</p>
  {/if}
  <ul>
    {#each detail.members as m (m.userId)}
      {@const check = checks[m.userId]}
      {@const pending = m.status === "pending"}
      <li class:pending>
        <div class="who">
          <span class="truncate"
            >{m.label}{#if m.userId === myId}{" "}<span class="tertiary">(you)</span>{/if}</span
          >
          <span class="badge">{m.role === "admin" ? "Admin" : "Member"}</span>
          {#if pending}<span class="badge">Pending</span>{/if}
        </div>
        <!-- Yours is at the top of the pane ("Your fingerprint"); once is enough. -->
        {#if m.userId !== myId}<code class="fingerprint" class:big={pending}>{check?.shown ?? m.fingerprint ?? "—"}</code>{/if}
        {#if check && !check.matches}
          <p class="caption error-text" role="alert">Fingerprint doesn't match this member's key. Don't approve or share.</p>
        {/if}
        {#if admin && m.userId !== myId}
          <div class="row" role="group" aria-label="Actions for {m.label}">
            {#if pending}
              <button class="mini primary" disabled={teams.working || !check?.matches} onclick={() => approve(m)}>Approve…</button>
            {:else if m.role === "admin"}
              <button class="mini" disabled={teams.working || isLastAdmin(detail, m.userId)} onclick={() => teams.setRole(m.userId, false).then(ok)}>Make member</button>
            {:else}
              <button class="mini" disabled={teams.working} onclick={() => teams.setRole(m.userId, true).then(ok)}>Make admin</button>
            {/if}
            <button class="mini destructive" disabled={teams.working} onclick={() => remove(m)}>Remove…</button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
</section>

{#if admin}
  <section class="settings-section" aria-labelledby="invites-title">
    <div class="settings-head"><h2 id="invites-title">Invites</h2></div>
    <p class="caption secondary">
      An email invite works once, for that address. A link works for 7 days, up to 10 people. Everyone who joins waits for your approval.
    </p>
    <form class="row" onsubmit={(e) => (e.preventDefault(), inviteEmail.trim() && invite(inviteEmail.trim()))}>
      <input class="grow" type="email" aria-label="Email" placeholder="name@example.com" bind:value={inviteEmail} />
      <button type="submit" disabled={teams.working || !inviteEmail.trim()}>Invite by email</button>
      <button type="button" disabled={teams.working} onclick={() => invite(null)}>Create invite link</button>
    </form>
    {#if created}
      <div class="banner" role="status">
        {#if created.email}
          <p>{created.emailed ? `Invite sent to ${created.email}.` : `HaryX couldn't email ${created.email}. Send them this link yourself.`}</p>
        {:else}
          <p>Send this link to the people you invite. It isn't shown again.</p>
        {/if}
        {#if created.link && !created.emailed}
          <div class="row">
            <code class="grow truncate">{created.link}</code>
            <button class="mini" onclick={() => copy(created!.link!)}>Copy link</button>
          </div>
        {/if}
        {#if created.code && !created.emailed}
          <div class="row">
            <span class="secondary">Code</span><code>{created.code}</code>
            <button class="mini" onclick={() => copy(created!.code!)}>Copy</button>
          </div>
        {/if}
      </div>
    {/if}
    {#if detail.invites.length > 0}
      <ul>
        {#each detail.invites as i (i.inviteId)}
          <li class="line">
            <span class="grow truncate">{i.email ?? "Code and link"}</span>
            <span class="caption tertiary">
              {[i.maxUses != null ? `${i.uses ?? 0} of ${i.maxUses} used` : "", expires(i.expiresAt)].filter(Boolean).join(" · ")}
            </span>
            <button class="mini destructive" disabled={teams.working} onclick={() => revoke(i.inviteId)}>Revoke…</button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}
<section class="settings-section" aria-labelledby="shares-title">
  <div class="settings-head"><h2 id="shares-title">Shared accounts</h2></div>
  {#if admin}
    <p class="caption secondary">
      Anyone who held a token could have copied it. Unshare stops new copies; Rotate after a new token cuts off old ones.
    </p>
  {/if}
  {#if detail.shares.length === 0}
    <p class="secondary">
      {admin ? "Nothing shared yet. Use Share on a setup-token or API-key account." : "Nothing is shared with you in this team yet."}
    </p>
  {:else}
    <ul>
      {#each detail.shares as s (s.shareId)}
        <li class="line">
          <span class="grow">
            <span class="truncate">{s.email}</span>
            <span class="caption tertiary">{s.kind === "api-key" ? "API key" : "Setup token"} · {holderNames(detail, s)}</span>
          </span>
          {#if admin}
            <button class="mini" disabled={teams.working} onclick={() => rotate(s)}>Rotate…</button>
            <button class="mini destructive" disabled={teams.working} onclick={() => unshare(s)}>Unshare…</button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>
<section class="settings-section" aria-labelledby="this-team-title">
  <div class="settings-head"><h2 id="this-team-title">{detail.name}</h2></div>
  {#if renaming != null}
    <form class="row" onsubmit={rename}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="grow" aria-label="Team name" maxlength="60" bind:value={renaming} autofocus />
      <button type="button" onclick={() => (renaming = null)}>Cancel</button>
      <button type="submit" class="primary" disabled={teams.working || !renaming.trim()}>Rename</button>
    </form>
    <p class="caption tertiary">Every member sees the new name.</p>
  {/if}
  <!-- Neutral first; leaving and deleting apart at the far end, in red, each behind a confirm. -->
  <div class="setting-actions">
    {#if admin && renaming == null}<button onclick={() => (renaming = detail.name)}>Rename…</button>{/if}
    <button class="destructive apart" disabled={teams.working || soleAdmin} onclick={leave} aria-describedby={soleAdmin ? "team-sole-admin" : undefined}>Leave team…</button>
    {#if admin}<button class="destructive" disabled={teams.working} onclick={deleteTeam}>Delete team…</button>{/if}
  </div>
  {#if soleAdmin}<p id="team-sole-admin" class="caption tertiary">You're the only admin, so you can't leave yet: make someone else admin first, or delete the team.</p>{/if}
</section>

<style>
  section,
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 560px;
  }
  form.row {
    flex-direction: row;
  }
  p {
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  li.line {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
  li.pending {
    padding: 8px 10px;
    border-radius: var(--radius-banner);
    background: var(--fill-strong);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .fingerprint {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--label-2);
    user-select: text;
  }
  .fingerprint.big {
    font-size: 16px;
    font-weight: 600;
    letter-spacing: 0.04em;
    color: inherit;
  }
  .banner {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .error-text {
    color: var(--red-text);
  }
</style>
