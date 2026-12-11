<script lang="ts">
  // HaryX › HaryX Account: sign in, consent to sync, unlock it with the passphrase, then sync
  // settings, preferences and account setup between machines; then privacy: showing this PC on
  // HaryX web, withdrawing a consent, exporting. Claude logins never leave this PC.
  // Mirrors macOS HaryXAccountPane.
  import { ask, save } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import ConsentDialog from "../components/ConsentDialog.svelte";
  import Setting from "../components/Setting.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";
  import {
    MIN_PASSPHRASE,
    PASSPHRASE_WARNING,
    SIGN_IN_LABEL,
    overwriteLine,
    passphraseProblem,
    providerName,
    syncedAgo,
  } from "../lib/account";
  import { api } from "../lib/api";
  import { CONSENT_COPY, HARYX_WEB, POLICY_VERSION, PRIVACY_POLICY } from "../lib/consent";
  import { haryxAccount as acct } from "../lib/haryx.svelte";
  import { store } from "../lib/store.svelte";
  import type { ConsentPurpose } from "../lib/types";

  let passphrase = $state("");
  let repeat = $state("");
  let formError = $state<string | null>(null);
  let working = $state(false);
  let changing = $state(false);

  let creating = $derived(acct.hasPassphrase === false);
  let user = $derived(acct.whoami?.user ?? null);
  let overwritten = $derived((acct.last?.ok ? acct.last.overwritten : acct.status?.overwritten) ?? []);
  let privacyNote = $state<string | null>(null);
  let privacyError = $state<string | null>(null);

  function openLink(url: string) {
    api.openLink(url).catch((e) => store.flash(String(e), true));
  }

  async function withdraw(purpose: ConsentPurpose) {
    const copy = CONSENT_COPY[purpose];
    const ok = await ask(copy.withdrawMessage, {
      title: copy.withdrawTitle,
      kind: "warning",
      okLabel: copy.withdrawButton,
      cancelLabel: "Cancel",
    });
    if (!ok) return;
    privacyError = await acct.setConsent(purpose, false);
    if (privacyError) privacyNote = null;
    else privacyNote = purpose === "mail_releases" ? "Release mail is off." : "Withdrawn. Its data is gone from HaryX's servers.";
  }

  function toggle(purpose: "machines" | "mail_releases", e: Event & { currentTarget: HTMLInputElement }) {
    const on = e.currentTarget.checked;
    // The box follows the consent, not the click: the dialog or the confirmation decides.
    e.currentTarget.checked = (purpose === "machines" ? acct.machinesConsent : acct.mailReleasesConsent) === true;
    if (on) acct.consentRequest = purpose;
    else void withdraw(purpose);
  }

  async function exportData() {
    const path = await save({
      defaultPath: `haryx-export-${new Date().toISOString().slice(0, 10)}.json`,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!path) return;
    privacyError = await acct.exportTo(path);
    privacyNote = privacyError
      ? null
      : "Saved. Synced data in it stays encrypted: only your sync passphrase opens it.";
  }

  onMount(() => {
    void acct.init();
  });

  function resetForm() {
    passphrase = "";
    repeat = "";
    formError = null;
  }

  async function submit(e: SubmitEvent, action: (p: string) => Promise<string | null>, twice: boolean) {
    e.preventDefault();
    formError = twice ? passphraseProblem(passphrase, repeat) : passphrase ? null : "Enter your sync passphrase.";
    if (formError) return;
    working = true;
    try {
      formError = await action(passphrase);
      if (!formError) {
        resetForm();
        changing = false;
      }
    } finally {
      working = false;
    }
  }
</script>

{#if acct.loadError && !acct.whoami}
  <div class="banner error" role="alert">
    {acct.loadError}
    <button class="plain" onclick={() => acct.refresh()}>Try again</button>
  </div>
{:else if !acct.whoami}
  <p class="secondary">Loading…</p>
{:else if !acct.signedIn || !user}
  <section class="settings-section" aria-labelledby="signin-title">
    {#if acct.signedOutFromWeb}
      <div class="banner" role="status">
        <strong>Signed out of HaryX from the web</strong>
        <span class="secondary">Sign in again to keep syncing. Everything on this PC keeps working.</span>
      </div>
    {/if}
    <div class="settings-head"><h2 id="signin-title">Sync between your machines</h2></div>
    <p class="lede">
      Sign in to sync settings, preferences and account setup between your PCs and Macs. Your Claude logins never
      leave this PC.
    </p>
    {#if acct.signIn.phase === "waiting"}
      <div class="row" role="status">
        <span class="spinner" aria-hidden="true"></span>
        <span>
          {acct.signIn.hasLink && !acct.signIn.browserOpened
            ? "Open the sign-in page to continue."
            : "Waiting for you to finish signing in in your browser…"}
        </span>
      </div>
      <div class="setting-actions">
        {#if acct.signIn.hasLink}
          <button class:primary={!acct.signIn.browserOpened} onclick={() => acct.openSignInPage()}>Open sign-in page</button>
        {/if}
        <button onclick={() => acct.cancelSignIn()}>Cancel</button>
      </div>
    {:else}
      {#if acct.signIn.phase === "error"}
        <div class="banner error" role="alert">{acct.signIn.message}</div>
      {/if}
      <div class="setting-actions">
        <button class="primary" onclick={() => acct.startSignIn()}>{acct.signIn.phase === "error" ? "Try again" : SIGN_IN_LABEL}</button>
      </div>
    {/if}
    <p class="settings-note">Signed out, HaryX sends nothing.</p>
  </section>
{:else}
  <section class="settings-section" aria-labelledby="who-title">
    <h2 id="who-title" class="visually-hidden">HaryX account</h2>
    <div class="setting who">
      <span class="setting-words">
        <strong class="truncate">{user.email}</strong>
        <span class="caption">Signed in with {providerName(user.provider)}</span>
      </span>
      <span class="setting-control"><button class="link" onclick={() => openLink(HARYX_WEB)}>Open HaryX on the web</button></span>
    </div>
  </section>

  {#if acct.needsSyncConsent}
    <section class="settings-section" aria-labelledby="consent-title">
      <div class="settings-head"><h2 id="consent-title">Sync</h2></div>
      {#if acct.problem?.consent && acct.syncConsent !== false}
        <p class="caption amber" role="status">{acct.problem.text}</p>
      {/if}
      <p class="secondary lede">
        Sync keeps settings, app preferences and account setup the same on your PCs and Macs. HaryX asks for your
        consent first.
      </p>
      <div class="setting-actions"><button class="primary" onclick={() => (acct.consentRequest = "sync")}>Turn on sync…</button></div>
    </section>
  {:else if !acct.unlocked}
    <section class="settings-section" aria-labelledby="unlock-title">
      <div class="settings-head"><h2 id="unlock-title">{creating ? "Set a sync passphrase" : "Unlock sync on this PC"}</h2></div>
      {#if acct.problem?.unlock}
        <p class="caption amber" role="status">{acct.problem.text}</p>
      {/if}
      {#if acct.hasPassphrase == null}
        {#if acct.loadError}
          <div class="banner error" role="alert">
            {acct.loadError}
            <button class="plain" onclick={() => acct.checkPassphrase()}>Try again</button>
          </div>
        {:else}
          <p class="secondary">Checking…</p>
        {/if}
      {:else}
        <p class="secondary lede">
          {creating
            ? "Everything HaryX syncs is encrypted with this passphrase before it leaves this PC. You enter it once on each machine."
            : "Enter the sync passphrase you set on your other machine."}
        </p>
        <form onsubmit={(e) => submit(e, (p) => acct.unlock(p), creating)}>
          <Setting label={creating ? "New passphrase" : "Passphrase"} for="pass">
            <input id="pass" type="password" autocomplete={creating ? "new-password" : "current-password"} bind:value={passphrase} />
          </Setting>
          {#if creating}
            <Setting label="Repeat it" for="pass2">
              <input id="pass2" type="password" autocomplete="new-password" bind:value={repeat} />
            </Setting>
          {/if}
          <div class="setting-actions">
            <button class="primary" type="submit" disabled={working}>{creating ? "Set passphrase" : "Unlock"}</button>
            {#if working}<span class="caption secondary">This takes a second…</span>{/if}
          </div>
          {#if creating}<p class="settings-note">At least {MIN_PASSPHRASE} characters. {PASSPHRASE_WARNING}</p>{/if}
          {#if formError}<p class="caption error-text" role="alert">{formError}</p>{/if}
        </form>
      {/if}
    </section>
  {:else if store.prefs}
    {@const prefs = store.prefs}
    <section class="settings-section" aria-labelledby="sync-title">
      <div class="settings-head"><h2 id="sync-title">Sync</h2></div>
      <SettingSwitch
        label="Sync this PC with your HaryX account"
        caption="Syncs at launch, every 15 minutes and shortly after a change. This switch stays on this PC."
        checked={prefs.syncEnabled}
        onchange={(on) => store.savePrefs({ syncEnabled: on })}
      />
      <div class="setting">
        <span class="setting-words" role="status">
          {#if acct.syncing}
            <span class="row"><span class="spinner" aria-hidden="true"></span><span class="secondary">Syncing…</span></span>
          {:else}
            <span class="secondary">{syncedAgo(acct.status?.lastSyncAt ?? null, store.now)}</span>
            {#if acct.problem}<span class="caption amber">{acct.problem.text}</span>{/if}
          {/if}
        </span>
        <span class="setting-control">
          <button disabled={acct.syncing || !prefs.syncEnabled} onclick={() => acct.syncNow()}>Sync now</button>
        </span>
      </div>
    </section>

    {#if overwritten.length > 0}
      <section class="settings-section" aria-labelledby="over-title">
        <div class="settings-head"><h2 id="over-title">Recent overwrites</h2></div>
        <ul>
          {#each overwritten.slice(0, 10) as o (`${o.at}-${o.kind}-${o.label}`)}
            <li class="setting">
              <span class="setting-words">
                <span>{overwriteLine(o)}</span>
                <span class="caption">{new Date(o.at * 1000).toLocaleString()}</span>
              </span>
            </li>
          {/each}
        </ul>
        <p class="settings-note">When two machines changed the same thing, the newer change won.</p>
      </section>
    {/if}

    <section class="settings-section" aria-labelledby="pass-title">
      <div class="settings-head"><h2 id="pass-title">Passphrase</h2></div>
      {#if changing}
        <form onsubmit={(e) => submit(e, (p) => acct.changePassphrase(p), true)}>
          <Setting label="New passphrase" for="new-pass">
            <input id="new-pass" type="password" autocomplete="new-password" bind:value={passphrase} />
          </Setting>
          <Setting label="Repeat it" for="new-pass2">
            <input id="new-pass2" type="password" autocomplete="new-password" bind:value={repeat} />
          </Setting>
          <div class="setting-actions">
            <button class="primary" type="submit" disabled={working}>Change passphrase</button>
            <button type="button" onclick={() => { changing = false; resetForm(); }}>Cancel</button>
          </div>
          <p class="settings-note">At least {MIN_PASSPHRASE} characters. {PASSPHRASE_WARNING}</p>
          {#if formError}<p class="caption error-text" role="alert">{formError}</p>{/if}
        </form>
      {:else}
        <Setting label="Sync passphrase" caption="Encrypts everything HaryX syncs. Each machine needs it once.">
          <button onclick={() => (changing = true)}>Change passphrase…</button>
        </Setting>
      {/if}
    </section>
  {/if}

  <section class="settings-section" aria-labelledby="privacy-title">
    <div class="settings-head"><h2 id="privacy-title">Privacy</h2></div>
    <!-- Not SettingSwitch: the switch follows the consent, not the click (see toggle). -->
    <label class="setting">
      <span class="setting-words"><span>Show this PC on HaryX web</span></span>
      <span class="setting-control">
        <input
          type="checkbox"
          role="switch"
          class="switch"
          checked={acct.machinesConsent === true}
          disabled={acct.machinesConsent == null || acct.working}
          onchange={(e) => toggle("machines", e)}
        />
      </span>
    </label>
    <label class="setting">
      <span class="setting-words"><span>Email me about new HaryX versions</span></span>
      <span class="setting-control">
        <input
          type="checkbox"
          role="switch"
          class="switch"
          checked={acct.mailReleasesConsent === true}
          disabled={acct.mailReleasesConsent == null || acct.working}
          onchange={(e) => toggle("mail_releases", e)}
        />
      </span>
    </label>
    {#if acct.syncConsent === true}
      <Setting label="Sync consent given">
        <button disabled={acct.working} onclick={() => withdraw("sync")}>Withdraw…</button>
      </Setting>
    {/if}
    <Setting label="Your data" caption="A copy of everything HaryX keeps about your account">
      <button disabled={acct.working} onclick={exportData}>Export…</button>
    </Setting>
    {#if privacyNote}<p class="caption secondary" role="status">{privacyNote}</p>{/if}
    {#if privacyError}<p class="caption error-text" role="alert">{privacyError}</p>{/if}
    {#if acct.machinesConsent == null}
      <p class="settings-note">HaryX could not read your consents. Check your connection.</p>
    {/if}
    <p class="settings-note policy">
      <button class="link caption" onclick={() => openLink(PRIVACY_POLICY)}>Privacy policy, version {POLICY_VERSION}</button>
    </p>
  </section>

  <section class="settings-section" aria-label="Account actions">
    <!-- Neutral first; deleting apart at the far end, in red, behind a confirm. -->
    <div class="setting-actions">
      <button onclick={() => acct.signOut()}>Sign out</button>
      <button class="destructive apart" onclick={() => acct.deleteAccount()}>Delete account…</button>
    </div>
    <p class="settings-note">Signing out forgets this PC's sync key. Your Claude accounts on this PC are not touched.</p>
  </section>
{/if}

{#if acct.consentRequest}
  <ConsentDialog purpose={acct.consentRequest} onclose={() => (acct.consentRequest = null)} />
{/if}

<style>
  section {
    max-width: 640px;
  }
  p {
    margin: 0;
  }
  .lede {
    font-size: 13px;
    max-width: 60ch;
    padding-bottom: 10px;
  }
  .policy {
    padding-top: 10px;
  }
  .who {
    border-top: none;
    font-size: 13px;
  }
  form {
    display: flex;
    flex-direction: column;
  }
  .setting :global(input[type="password"]) {
    width: 240px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  section > .row {
    padding-bottom: 8px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .banner {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-bottom: 12px;
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    color: var(--label-2);
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .link:hover {
    color: var(--label);
  }
  .amber {
    color: var(--amber-text);
  }
  .error-text {
    color: var(--red-text);
  }
  .spinner {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid var(--track);
    border-top-color: var(--cyan);
    animation: spin 0.8s linear infinite;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 2.4s;
    }
  }
</style>
