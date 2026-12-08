<script lang="ts">
  // Recent Codex sessions under the account cards (macOS CodexSessionsList): where each ran, on which
  // account, and whether it hit a limit. "Continue on Another Account" opens a terminal with
  // `handoff <id> <num>` in the session's folder: Codex switches, then resumes the session.
  import { codex } from "../lib/codex.svelte";
  import { codexName, handoffTargets, sessionDetail, sessionTitle, type CodexSession } from "../lib/codex";
  import { store } from "../lib/store.svelte";
  import { relativeTime } from "../lib/text";
  import type { MenuSection } from "./MenuButton.svelte";
  import Icon from "./Icon.svelte";
  import MenuButton from "./MenuButton.svelte";

  /** Only this account's sessions (the details panel); every session without it (Sessions). */
  let { account = null }: { account?: number | null } = $props();
  let sessions = $derived(account == null ? codex.sessions : (codex.sessions?.filter((s) => s.account?.num === account) ?? null));

  let reading = $state(false);

  async function reload() {
    reading = true;
    try {
      await codex.loadSessions();
    } finally {
      reading = false;
    }
  }

  $effect(() => {
    if (codex.sessions === null) void codex.loadSessions();
  });

  function menu(s: CodexSession): MenuSection[] {
    return [
      {
        heading: "Continue on",
        items: handoffTargets(s, codex.accounts).map((a) => ({ label: codexName(a), onpick: () => codex.handoff(s.id, a, s.cwd) })),
      },
    ];
  }
</script>

<section class="sessions" aria-label="Recent Codex sessions">
  {#if account == null}
    <div class="head">
      <p class="caption secondary">
        Recent Codex sessions on this PC, newest first. A session that hit its limit can continue on another account.
      </p>
      <button class="plain icon-btn" aria-label="Refresh Codex sessions" title="Refresh" disabled={reading} onclick={reload}
        ><Icon name="refresh" spinning={reading} /></button
      >
    </div>
  {/if}
  {#if sessions === null}
    <p class="caption secondary" role="status">Reading your Codex sessions…</p>
  {:else if sessions.length === 0}
    <p class="caption secondary">No Codex sessions yet.</p>
  {:else}
    <ul class="list">
      {#each sessions as s (s.id)}
        {@const targets = handoffTargets(s, codex.accounts)}
        <li>
          <div class="text">
            <div class="title">
              <strong class="truncate" title={s.id}>{sessionTitle(s)}</strong>
              {#if s.limitReached}<span class="caption limit"><Icon name="warning" size={12} />Limit reached</span>{/if}
            </div>
            <span class="caption secondary truncate" title={s.cwd ?? s.id}>{sessionDetail(s, store.now, relativeTime)}</span>
          </div>
          <MenuButton
            label="Continue on Another Account"
            title={targets.length
              ? "Switch Codex to the account you pick, then resume this session in a terminal"
              : "Add another signed-in Codex account to continue this session on it"}
            disabled={targets.length === 0}
            sections={menu(s)}
          />
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .list {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    background: var(--surface);
    border: 1px solid var(--separator);
    border-radius: var(--radius-card);
    overflow: hidden;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
  }
  li + li {
    border-top: 1px solid var(--separator);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .limit {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--amber-text);
    font-weight: 600;
    white-space: nowrap;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .head p {
    flex: 1;
    margin: 0;
  }
  .icon-btn {
    display: inline-flex;
  }
</style>
