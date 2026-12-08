<script lang="ts">
  // HaryX › Team: your fingerprint, your teams, create or join one, and the selected team's members,
  // invites and shared accounts. Mirrors macOS TeamPane (same order, same words).
  import { haryxAccount as acct } from "../lib/haryx.svelte";
  import { openPane } from "../lib/nav";
  import { FINGERPRINT_HELP, type PendingInvite } from "../lib/team";
  import { teams } from "../lib/team.svelte";
  import TeamDetailView from "../components/TeamDetail.svelte";

  type Form = { kind: "create" } | { kind: "join"; code: string; teamName: string | null } | null;

  let code = $state("");
  let form = $state<Form>(null);
  let teamName = $state("");
  let label = $state("");
  let formError = $state<string | null>(null);
  let notice = $state<string | null>(null);

  let selected = $derived(teams.list?.teams.find((t) => t.teamId === teams.selectedTeamId) ?? null);
  let noTeams = $derived(teams.list != null && teams.list.teams.length === 0);

  function openForm(next: Form) {
    form = next;
    formError = null;
    notice = null;
    teamName = "";
    label = "";
  }

  function acceptInvite(i: PendingInvite) {
    openForm({ kind: "join", code: i.inviteId, teamName: i.teamName });
  }

  function joinWithCode() {
    const value = code.trim();
    if (value) openForm({ kind: "join", code: value, teamName: null });
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!form || !label.trim()) return;
    if (form.kind === "create") {
      if (!teamName.trim()) return;
      const r = await teams.create(teamName.trim(), label.trim());
      if (!r.ok) formError = r.error;
      else form = null;
      return;
    }
    const r = await teams.join(form.code, label.trim());
    if (!r.ok) {
      formError = r.error;
      return;
    }
    form = null;
    code = "";
    notice = `You asked to join ${r.value.name}. An admin approves you before anything is shared with you.`;
  }
</script>

{#if !acct.signedIn}
  <section class="settings-section" aria-labelledby="team-gate">
    <div class="settings-head"><h2 id="team-gate">Team</h2></div>
    <p class="secondary">Unlock sync first: sign in to HaryX and unlock sync on this PC. Teams seal every shared token with your sync key.</p>
    <div class="row"><button onclick={() => openPane("account")}>Account &amp; sync…</button></div>
  </section>
{:else if !acct.unlocked}
  <section class="settings-section" aria-labelledby="team-gate">
    <div class="settings-head"><h2 id="team-gate">Team</h2></div>
    <p class="secondary">Unlock sync first. Teams seal every shared token with your sync key.</p>
    <div class="row"><button onclick={() => openPane("account")}>Account &amp; sync…</button></div>
  </section>
{:else}
  <section class="settings-section" aria-labelledby="teams-title">
    <div class="settings-head"><h2 id="teams-title">Your teams</h2></div>
    <p class="caption secondary">
      A team admin can share setup-token and API-key accounts with members. Browser logins never leave this PC.
    </p>
    {#if teams.list?.fingerprint}
      <div class="field" title={FINGERPRINT_HELP}>
        <span class="secondary">Your fingerprint</span>
        <code class="fingerprint">{teams.list.fingerprint}</code>
      </div>
      <p class="caption tertiary">Admins see this code when they approve you. If theirs differs, don't trust the request.</p>
    {/if}
    {#if teams.error}
      <div class="banner error" role="alert">
        {teams.error}
        <button class="plain" onclick={() => teams.reload()}>Try again</button>
      </div>
    {/if}
    {#if noTeams}
      <p class="secondary">You're not in a team yet. Create one, or join with an invite.</p>
    {:else if teams.list}
      <div class="team-list" role="radiogroup" aria-label="Your teams">
        {#each teams.list.teams as t (t.teamId)}
          <button
            role="radio"
            aria-checked={t.teamId === teams.selectedTeamId}
            class:chosen={t.teamId === teams.selectedTeamId}
            onclick={() => teams.select(t.teamId)}
          >
            <span>{t.name}</span>
            <span class="caption tertiary"
              >{t.status === "pending" ? "Waiting for approval" : `${t.role === "admin" ? "Admin" : "Member"} · ${t.memberCount} ${t.memberCount === 1 ? "member" : "members"}`}</span
            >
          </button>
        {/each}
      </div>
    {:else if teams.loading}
      <p class="secondary">Loading…</p>
    {/if}
    <div class="row">
      <button disabled={teams.loading} onclick={() => teams.reload()}>Refresh</button>
      <button onclick={() => openForm({ kind: "create" })}>Create team…</button>
    </div>
  </section>

  <section class="settings-section" aria-labelledby="join-title">
    <div class="settings-head"><h2 id="join-title">Join a team</h2></div>
    {#each teams.list?.invites ?? [] as i (i.inviteId)}
      <div class="row">
        <span class="grow">Email invite to <strong>{i.teamName}</strong> from {i.invitedBy}</span>
        <button onclick={() => acceptInvite(i)}>Accept…</button>
      </div>
    {/each}
    <form class="row" onsubmit={(e) => (e.preventDefault(), joinWithCode())}>
      <input class="grow" aria-label="Invite code or link" placeholder="Paste a code or a haryx.wecoap.com link" bind:value={code} />
      <button type="submit" disabled={!code.trim()}>Join…</button>
    </form>
    {#if notice}<p class="caption secondary" role="status">{notice}</p>{/if}
  </section>

  {#if form}
    <section aria-labelledby="form-title">
      <form onsubmit={submit}>
        {#if form.kind === "create"}
          <h2 id="form-title">Create a team</h2>
          <p class="caption secondary">You'll be the team's admin. Invite people, approve them, then share accounts.</p>
          <div class="field">
            <label for="team-name">Team name</label>
            <!-- svelte-ignore a11y_autofocus -->
            <input id="team-name" placeholder="e.g. Studio" maxlength="60" bind:value={teamName} autofocus />
          </div>
        {:else}
          <h2 id="form-title">{form.teamName ? `Join ${form.teamName}` : "Join a team"}</h2>
          <p class="caption secondary">
            Your name in the team, as other members see it. An admin approves you before anything is shared with you.
          </p>
        {/if}
        <div class="field">
          <label for="team-label">Your name in the team</label>
          <input id="team-label" placeholder="e.g. Hai" maxlength="60" bind:value={label} />
        </div>
        {#if formError}<p class="caption error-text" role="alert">{formError}</p>{/if}
        <div class="row">
          <button type="button" onclick={() => (form = null)}>Cancel</button>
          <button
            type="submit"
            class="primary"
            disabled={teams.working || !label.trim() || (form.kind === "create" && !teamName.trim())}
            >{form.kind === "create" ? "Create" : "Join"}</button
          >
        </div>
      </form>
    </section>
  {/if}

  {#if selected?.status === "pending"}
    <p class="secondary" role="status">
      Waiting for an admin of {selected.name} to approve you. Tell them your fingerprint so they can check it.
    </p>
  {:else if teams.detail}
    <TeamDetailView />
  {/if}
{/if}

<style>
  section,
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 560px;
  }
  p {
    margin: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  form.row {
    flex-direction: row;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .field {
    display: grid;
    grid-template-columns: 150px minmax(0, 280px);
    align-items: center;
    gap: 8px;
  }
  .field label {
    color: var(--label-2);
  }
  .fingerprint {
    font-family: var(--font-mono);
    font-size: 15px;
    font-weight: 600;
    letter-spacing: 0.04em;
    user-select: text;
  }
  .team-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .team-list button {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    text-align: start;
  }
  /* Selection is a fill change, not a ring (DESIGN.md "The Glass Is Chrome Rule"). */
  .team-list button.chosen {
    background: color-mix(in srgb, var(--cyan-ink) 18%, transparent);
  }
  @media (forced-colors: active) {
    .team-list button.chosen {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
  }
  .banner {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .error-text {
    color: var(--red-text);
  }
</style>
