<script lang="ts">
  // `haryx ai ci`: keep a GitHub Actions secret or a GitLab CI/CD variable (CLAUDE_CODE_OAUTH_TOKEN, or
  // ANTHROPIC_API_KEY for an API key) filled with the token account that has the most quota left. The
  // CLI pushes through the user's `gh` or `glab`; the backend syncs every 5 minutes while there are targets (`src-tauri/src/ci.rs`).
  // Mirrors macOS CISecretsView.
  import { onMount } from "svelte";
  import RemoveCiTargetDialog from "../components/RemoveCiTargetDialog.svelte";
  import { ciSecrets } from "../lib/ci.svelte";
  import {
    accountGroups,
    defaultSecret,
    followText,
    headroomText,
    placeText,
    tokenAccounts,
    type CiTarget,
  } from "../lib/ci";
  import { store } from "../lib/store.svelte";
  import { relativeTime } from "../lib/text";

  /** OWNER/REPO, or a GitHub URL the CLI turns into one. */
  const REPO_RE = /^(https:\/\/github\.com\/)?[A-Za-z0-9][A-Za-z0-9-]*\/[A-Za-z0-9._][A-Za-z0-9._-]*\/?$/;
  /** GROUP/PROJECT (groups may nest), or a GitLab URL the CLI turns into one. */
  const GITLAB_RE = /^(https:\/\/gitlab\.com\/)?[A-Za-z0-9_][A-Za-z0-9._-]*(\/[A-Za-z0-9_][A-Za-z0-9._-]*){1,20}\/?$/;
  const GITLAB_URL = "https://gitlab.com/";
  const GITHUB_URL = "https://github.com/";

  let status = $derived(ciSecrets.status);
  let accounts = $derived(tokenAccounts(status));
  let groups = $derived(accountGroups(accounts));
  let busy = $derived(ciSecrets.working != null);

  let repo = $state("");
  let environment = $state("");
  let secret = $state("");
  let gitlab = $state(false);
  let follow = $state("best");
  let removing = $state<CiTarget | null>(null);

  let pinned = $derived(follow.startsWith("account:") ? (accounts.find((a) => `account:${a.email}` === follow) ?? null) : null);
  let repoOk = $derived((gitlab ? GITLAB_RE : REPO_RE).test(repo.trim()));

  /** A pasted URL picks its own forge. */
  function repoInput() {
    const text = repo.trim();
    if (text.startsWith(GITLAB_URL)) gitlab = true;
    else if (text.startsWith(GITHUB_URL)) gitlab = false;
  }

  const time = (iso: string | null | undefined) => (iso ? new Date(iso).getTime() : NaN);

  function when(iso: string | null | undefined): string {
    const t = time(iso);
    // "1 Dec, 14:05": the month in words, never an all-number date that reads differently by region.
    return Number.isNaN(t)
      ? "—"
      : new Date(t).toLocaleString(undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
  }

  /** "Carries b@example.com, pushed 5 min ago", or "Not pushed yet". */
  function carries(t: CiTarget): string {
    if (!t.pushedAccount) return "Not pushed yet";
    const at = time(t.pushedAt);
    return Number.isNaN(at) ? `Carries ${t.pushedAccount}` : `Carries ${t.pushedAccount}, pushed ${relativeTime(at, store.now)}`;
  }

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!repoOk || busy) return;
    const ok = await ciSecrets.add({ repo, environment, secret, follow, gitlab });
    if (ok) {
      repo = "";
      environment = "";
      secret = "";
      follow = "best";
    }
  }

  onMount(() => void ciSecrets.load());
</script>

{#if status}
  <section class="settings-section" aria-labelledby="ci-targets">
    <div class="settings-head">
      <h2 id="ci-targets">Secrets</h2>
      {#if status.targets.length > 0}
        <button class="mini" disabled={busy} onclick={() => ciSecrets.sync()}>
          {ciSecrets.working === "all" ? "Syncing…" : "Sync all"}
        </button>
      {/if}
    </div>
    <p class="settings-note">
      HaryX keeps each secret filled with the token account it follows and checks every 5 minutes, pushing only when that
      account changes, through your gh or glab sign-in. Tokens never pass through the app.
    </p>
    {#if status.targets.length === 0}
      <div class="empty">
        <p>No secrets yet. Add a repository below to keep its Claude token current.</p>
        <p class="caption secondary">
          Pushing a secret needs the GitHub CLI signed in (<code>gh auth login</code>) or, for GitLab, the GitLab CLI
          (<code>glab auth login</code>), and a setup-token account: run
          <code>claude setup-token</code>, then add the token in HaryX (Accounts, Add an account).
        </p>
      </div>
    {:else}
      <ul class="targets">
        {#each status.targets as t (t.id)}
          {@const working = ciSecrets.working === t.id}
          <li>
            <div class="who">
              <span class="truncate" title={t.id}><strong>{placeText(t)}</strong> <span class="secondary">{t.secret}</span></span>
              <span class="caption secondary">
                {followText(t)}{" · "}<span title={t.pushedAt ? when(t.pushedAt) : undefined}>{carries(t)}</span>
              </span>
              {#if t.lastError}
                <span class="caption fail" role="status">{t.lastError}</span>
              {/if}
            </div>
            <button class="mini" disabled={busy} onclick={() => ciSecrets.sync(t.id)}>{working ? "Syncing…" : "Sync now"}</button>
            <button class="mini destructive" disabled={busy} onclick={() => (removing = t)}>Remove</button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="settings-section" aria-labelledby="ci-add">
    <div class="settings-head"><h2 id="ci-add">Add a secret</h2></div>
    <form class="add" onsubmit={add}>
      <span id="ci-forge-label">Hosted on</span>
      <div class="forge">
        <div class="filter" role="group" aria-labelledby="ci-forge-label">
          <button type="button" class="seg" class:on={!gitlab} aria-pressed={!gitlab} onclick={() => (gitlab = false)}>GitHub</button>
          <button type="button" class="seg" class:on={gitlab} aria-pressed={gitlab} onclick={() => (gitlab = true)}>GitLab</button>
        </div>
        <span class="caption secondary">
          {#if gitlab}
            A GitLab CI/CD variable, pushed with the GitLab CLI: sign in with <code>glab auth login</code>
          {:else}
            A GitHub Actions secret, pushed with the GitHub CLI: sign in with <code>gh auth login</code>
          {/if}
        </span>
      </div>
      <label for="ci-repo">{gitlab ? "Project" : "Repository"}</label>
      <input
        id="ci-repo"
        bind:value={repo}
        oninput={repoInput}
        placeholder={gitlab ? "group/project" : "acme/app"}
        autocomplete="off"
        spellcheck="false"
        aria-describedby="ci-repo-hint"
        aria-invalid={repo.trim() !== "" && !repoOk}
      />
      <span id="ci-repo-hint" class="caption secondary hint">
        {gitlab ? "GROUP/PROJECT (groups may nest) or its GitLab URL" : "OWNER/REPO or its GitHub URL"}
      </span>
      <label for="ci-env">{gitlab ? "Environment scope" : "Environment"}</label>
      <input
        id="ci-env"
        bind:value={environment}
        placeholder={gitlab ? "Environment scope (optional)" : "none"}
        autocomplete="off"
        spellcheck="false"
        aria-describedby="ci-env-hint"
      />
      <span id="ci-env-hint" class="caption secondary hint">
        {gitlab
          ? "Optional: a variable for one environment scope (wildcards like review/* work) instead of all"
          : "Optional: a deployment environment's secret instead of the repository's"}
      </span>
      <label for="ci-follow">Follow</label>
      <select id="ci-follow" bind:value={follow}>
        <option value="best">Most quota left</option>
        {#if groups.length > 0}
          <optgroup label="Most quota left in a group">
            {#each groups as g (g)}<option value="group:{g}">Group {g}</option>{/each}
          </optgroup>
        {/if}
        {#if accounts.length > 0}
          <optgroup label="Always this account">
            {#each accounts as a (a.email)}<option value="account:{a.email}">{a.email}</option>{/each}
          </optgroup>
        {/if}
      </select>
      <label for="ci-secret">{gitlab ? "Variable name" : "Secret name"}</label>
      <input id="ci-secret" bind:value={secret} placeholder={defaultSecret(pinned)} autocomplete="off" spellcheck="false" />
      <div class="actions">
        {#if repo.trim() !== "" && !repoOk}<span class="caption fail">
            {gitlab ? "Use GROUP/PROJECT (groups may nest) or its GitLab URL." : "Use OWNER/REPO or its GitHub URL."}
          </span>{/if}
        <button type="submit" class="primary" disabled={!repoOk || busy}>{ciSecrets.working === "add" ? "Adding…" : "Add and push"}</button>
      </div>
    </form>
  </section>

  <section class="settings-section" aria-labelledby="ci-accounts">
    <div class="settings-head"><h2 id="ci-accounts">Token accounts</h2></div>
    {#if accounts.length === 0}
      <p class="secondary">
        No setup-token or API-key accounts. Browser logins can't be used in CI: run <code>claude setup-token</code> and add the
        token in HaryX.
      </p>
    {:else}
      <ul class="accounts">
        {#each accounts as a (a.email)}
          <li>
            <span class="truncate">{a.email}</span>
            {#if a.groups.length}<span class="tertiary truncate">{a.groups.join(", ")}</span>{/if}
            <span class="secondary pct">{headroomText(a)}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{:else if ciSecrets.error}
  <div class="banner error" role="alert">
    {ciSecrets.error} If this haryx has no <code>ai ci</code> command, upgrade it in Backup & maintenance.
  </div>
  <p><button onclick={() => ciSecrets.load()}>Try again</button></p>
{:else}
  <p class="secondary" role="status">Loading CI secrets…</p>
{/if}

{#if removing}
  <RemoveCiTargetDialog target={removing} onclose={() => (removing = null)} />
{/if}

<style>
  section p {
    margin: 4px 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .empty {
    padding: 8px 0;
  }
  .targets li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 0;
    border-top: 1px solid var(--separator);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .fail {
    color: var(--red-text);
    overflow-wrap: anywhere;
  }
  .add {
    display: grid;
    grid-template-columns: 120px minmax(0, 1fr);
    align-items: center;
    gap: 8px 12px;
    padding: 10px 0;
    border-top: 1px solid var(--separator);
  }
  .forge {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 12px;
  }
  /* The segmented choice, as the filter atop Agents. */
  .filter {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border-radius: 7px;
    background: var(--fill);
  }
  .seg {
    padding: 3px 10px;
    border-radius: 5px;
    font-size: 12px;
    font-weight: 500;
    color: var(--label-2);
    background: transparent;
  }
  .seg:hover:not(.on) {
    color: var(--label);
  }
  .seg.on {
    color: var(--label);
    background: var(--fill-strong);
    font-weight: 600;
  }
  .add .hint {
    grid-column: 2;
    margin-top: -4px;
  }
  .add .actions {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
  }
  .accounts li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    gap: 12px;
    padding: 5px 0;
    border-top: 1px solid var(--separator);
  }
  .pct {
    font-variant-numeric: tabular-nums;
    text-align: right;
    min-width: 72px;
  }
</style>
