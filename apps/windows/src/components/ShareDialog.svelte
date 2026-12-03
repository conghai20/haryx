<script lang="ts">
  // Share with Team: pick a team you admin, then everyone in it or chosen members. A setup token
  // first needs the terms warning confirmed, which adds `--accept-risk`. Mirrors macOS ShareAccountSheet.
  import { onMount } from "svelte";
  import { store } from "../lib/store.svelte";
  import { SHARE_TERMS_CONFIRM, SHARE_TERMS_MESSAGE, isSetupToken, shareCandidates, type TeamDetail } from "../lib/team";
  import { teams } from "../lib/team.svelte";
  import { displayName } from "../lib/tide";
  import type { Account } from "../lib/types";

  let { account, onclose }: { account: Account; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let teamId = $state<string | null>(
    teams.adminTeams.find((t) => t.teamId === teams.selectedTeamId)?.teamId ?? teams.adminTeams[0]?.teamId ?? null,
  );
  let detail = $state<TeamDetail | null>(null);
  let everyone = $state(true);
  let chosen = $state<string[]>([]);
  let acceptedRisk = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);

  let setupToken = $derived(isSetupToken(account));
  let candidates = $derived(detail ? shareCandidates(detail) : []);
  let canShare = $derived(
    teamId != null && !loading && !teams.working && (everyone || chosen.length > 0) && (!setupToken || acceptedRisk),
  );

  onMount(() => dialog.showModal());

  $effect(() => {
    const id = teamId;
    if (id) void loadMembers(id);
  });

  async function loadMembers(id: string) {
    loading = true;
    chosen = [];
    const r = await teams.members(id);
    if (teamId !== id) return;
    loading = false;
    if (r.ok) {
      detail = r.value;
      error = null;
    } else {
      detail = null;
      error = r.error;
    }
  }

  function toggle(userId: string, on: boolean) {
    chosen = on ? [...chosen, userId] : chosen.filter((c) => c !== userId);
  }

  async function share(e: SubmitEvent) {
    e.preventDefault();
    if (!teamId || !canShare) return;
    const r = await teams.share(String(account.number), teamId, everyone ? null : chosen, setupToken && acceptedRisk);
    if (!r.ok) {
      error = r.error;
      return;
    }
    const whom = everyone ? "everyone in the team" : `${chosen.length} member${chosen.length === 1 ? "" : "s"}`;
    store.flash(`Shared ${displayName(account)} with ${whom}.`);
    dialog.close();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="share-title" onclose={onclose}>
  <form onsubmit={share}>
    <h2 id="share-title">Share {displayName(account)}</h2>
    <p class="caption secondary">
      Each member gets a copy of the {setupToken ? "setup token" : "API key"}, sealed to their own key. You can unshare or rotate it from Team.
    </p>
    {#if teams.adminTeams.length > 1}
      <label class="field">
        <span>Team</span>
        <select bind:value={teamId}>
          {#each teams.adminTeams as t (t.teamId)}<option value={t.teamId}>{t.name}</option>{/each}
        </select>
      </label>
    {/if}
    <fieldset>
      <legend>Share with</legend>
      <label class="choice"><input type="radio" name="whom" checked={everyone} onchange={() => (everyone = true)} /> Everyone in the team</label>
      <label class="choice"><input type="radio" name="whom" checked={!everyone} onchange={() => (everyone = false)} /> Chosen members</label>
      {#if !everyone}
        <div class="members">
          {#if loading}
            <p class="caption secondary">Loading members…</p>
          {:else if candidates.length === 0}
            <p class="caption secondary">No other active members yet. Invite and approve someone first.</p>
          {:else}
            {#each candidates as m (m.userId)}
              <label class="choice">
                <input type="checkbox" checked={chosen.includes(m.userId)} onchange={(e) => toggle(m.userId, e.currentTarget.checked)} />
                <span class="truncate">{m.label}</span>
                <span class="caption tertiary">{m.role === "admin" ? "Admin" : "Member"}</span>
              </label>
            {/each}
          {/if}
        </div>
      {/if}
    </fieldset>
    {#if setupToken}
      <fieldset class="risk">
        <legend>Before you share a setup token</legend>
        <p class="warn">{SHARE_TERMS_MESSAGE}</p>
        <p class="caption secondary">
          Anyone you share it with could copy the token. Unsharing stops new copies; only Rotate, with a new setup token, cuts off old ones.
        </p>
        <label class="choice"><input type="checkbox" bind:checked={acceptedRisk} /> {SHARE_TERMS_CONFIRM}</label>
      </fieldset>
    {/if}
    {#if error}<p class="caption error-text" role="alert">{error}</p>{/if}
    <div class="buttons">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!canShare}>Share</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(460px, calc(100vw - 32px));
    padding: 20px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  p {
    margin: 0;
  }
  .field {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  fieldset {
    margin: 0;
    padding: 6px 8px;
    border: 1px solid var(--separator);
    border-radius: var(--radius-banner);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  legend {
    padding: 0 4px;
    color: var(--label-2);
  }
  .members {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-inline-start: 22px;
    max-height: 200px;
    overflow-y: auto;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .warn {
    color: var(--amber);
    font-weight: 600;
  }
  .error-text {
    color: var(--red);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
