<script lang="ts">
  // Setup profiles' "This machine": every skill, MCP server and plugin a coding agent on this PC can
  // use, one column per agent (`haryx ai profile agents --json`), with a side panel for the row picked
  // and an optional column comparing with a saved profile. Read when the page opens and on Refresh.
  // The side panel's Add / Replace buttons and each agent column's menu open the share preview
  // (`haryx ai profile agents share`); after a share a notice offers Undo.
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import { describeError } from "../lib/errors";
  import { store } from "../lib/store.svelte";
  import {
    agentName, cellState, COMPARE_WORDS, compareState, compareSummary, hasGap, inventoryArgs, KINDS, parseAgentInventory,
    rowsOf, shareChoice, STATUS_WORDS, stepRow, matchesQuery, newestAgent, viaWords, type AgentInventory, type CellState, type InventoryItem, type ItemKind,
  } from "../lib/agentInventory";
  import { bytesText } from "../lib/text";
  import { rollbackArgs, sharedNotice, type SharePlan, type ShareRequest } from "../lib/agentShare";
  import Icon, { type IconName } from "../components/Icon.svelte";
  import ContextMenu from "../components/ContextMenu.svelte";
  import MenuButton, { type MenuSection } from "../components/MenuButton.svelte";
  import AgentShareDialog from "../components/AgentShareDialog.svelte";

  let { profiles }: { profiles: string[] } = $props();

  /** The search field shows once a kind has more rows than this. */
  const SEARCH_FROM = 7;

  let inv = $state<AgentInventory | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let kind = $state<ItemKind>("skill");
  let onlyGaps = $state(false);
  let query = $state("");
  let against = $state("");
  let selectedKey = $state<string | null>(null);
  /** Only the newest read lands: a slow compare must not overwrite a later plain read. */
  let request = 0;

  let agentIds = $derived(inv?.agents.map((a) => a.id) ?? []);
  let allRows = $derived(inv ? rowsOf(inv, kind) : []);
  let rows = $derived(
    allRows
      .filter((r) => !onlyGaps || hasGap(r, agentIds))
      .filter((r) => !query.trim() || matchesQuery(r.name, query)),
  );
  let showSearch = $derived(allRows.length > SEARCH_FROM);
  const keyOf = (r: InventoryItem) => `${r.kind}:${r.name}`;
  let selected = $derived(rows.find((r) => keyOf(r) === selectedKey) ?? null);
  let coversNote = $derived(inv?.against ? inv.against.covers.map(agentName).join(", ") : "");
  /** Skills and MCP servers can be shared; plugins cannot. */
  let shareKind = $derived(kind === "plugin" ? null : kind);
  /** The share preview being shown. */
  let shareRequest = $state<ShareRequest | null>(null);
  /** After a share: what it did and the backup Undo restores. */
  let notice = $state<{ text: string; failed: boolean; backupId: string | null } | null>(null);
  let undoing = $state(false);
  /** An agent column's open menu, at its header button. */
  let columnMenu = $state<{ agent: string; x: number; y: number; trigger: HTMLElement } | null>(null);

  async function load() {
    const mine = ++request;
    loading = true;
    error = null;
    try {
      const next = parseAgentInventory(await api.json<unknown>(inventoryArgs(against || null)));
      if (mine === request) inv = next;
    } catch (e) {
      if (mine === request) error = describeError(e, "Couldn't read the coding agents").text;
    } finally {
      if (mine === request) loading = false;
    }
  }

  const CELL: Record<CellState, { icon: IconName; words: string }> = {
    uses: { icon: "check", words: "uses it" },
    none: { icon: "minus", words: "does not have it" },
    differs: { icon: "differs", words: "has a different copy" },
    off: { icon: "power", words: "has it turned off" },
    problem: { icon: "warning", words: "has a problem" },
  };

  /** The key under the table, in the cells' own symbols and colours. */
  const LEGEND: { state: CellState | "secret"; icon: IconName; words: string }[] = [
    { state: "uses", icon: "check", words: "uses it" },
    { state: "differs", icon: "differs", words: "different copy" },
    { state: "none", icon: "minus", words: "does not have it" },
    { state: "off", icon: "power", words: "off" },
    { state: "secret", icon: "key", words: "holds a secret" },
    { state: "problem", icon: "warning", words: "needs attention" },
  ];

  function cell(row: InventoryItem, agent: string) {
    const { state, entry } = cellState(row, agent);
    const status = entry && state === "problem" ? STATUS_WORDS[entry.status] ?? entry.status : null;
    const secret = entry?.status === "secret" || entry?.status === "needs-secret";
    const words = status ? `${CELL[state].words}: ${status.toLowerCase()}` : CELL[state].words;
    return { state, icon: secret ? ("key" as const) : CELL[state].icon, label: `${agentName(agent)} ${words}` };
  }

  function share(to: string, names: string[], replace: boolean) {
    if (shareKind) shareRequest = { to, kind: shareKind, names, replace };
  }

  function shared(plan: SharePlan) {
    notice = { text: sharedNotice(plan), failed: plan.failed !== null, backupId: plan.backupId };
    void load();
  }

  async function undo(backupId: string) {
    undoing = true;
    const ok = await store.run("Undoing the share", rollbackArgs(backupId), { success: "Restored what the share changed" });
    undoing = false;
    if (ok) {
      notice = null;
      void load();
    }
  }

  function openColumnMenu(e: MouseEvent, agent: string) {
    const trigger = e.currentTarget as HTMLElement;
    const r = trigger.getBoundingClientRect();
    columnMenu = { agent, x: r.left, y: r.bottom + 4, trigger };
  }

  function closeColumnMenu() {
    columnMenu?.trigger.focus();
    columnMenu = null;
  }

  function columnSections(agent: string): MenuSection[] {
    const n = nameOf(agent);
    return [{
      heading: null,
      items: [
        { label: `Copy the ${searchNoun} ${n} lacks…`, onpick: () => share(agent, [], false) },
        { label: `Copy the ${searchNoun} ${n} lacks, including different copies…`, onpick: () => share(agent, [], true) },
      ],
    }];
  }

  /** Up and down step the selection (and the side panel) through the rows shown; Escape closes it. */
  function rowKeys(e: KeyboardEvent) {
    if (e.key === "Escape" && selectedKey) {
      selectedKey = null;
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const next = stepRow(rows.map(keyOf), selectedKey, e.key === "ArrowDown" ? 1 : -1);
    if (next === null) return;
    selectedKey = next;
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-key="${CSS.escape(next)}"]`)?.focus();
  }

  const nameOf = (id: string) => inv?.agents.find((a) => a.id === id)?.name ?? agentName(id);
  const kindTitle = (k: ItemKind) => KINDS.find((x) => x.kind === k)?.title ?? k;
  // "Search MCP servers" keeps its acronym; the others read in lower case.
  let searchNoun = $derived(kind === "mcp" ? kindTitle(kind) : kindTitle(kind).toLowerCase());
  /** "9 Dec 2026 · 576.0 KB" for a skill folder; null when the CLI sent neither. */
  function changedWords(e: { modified?: string | null; bytes?: number | null }): string | null {
    const date = e.modified ? new Date(e.modified).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }) : null;
    const parts = [date, e.bytes != null ? bytesText(e.bytes) : null].filter((p) => p !== null);
    return parts.length > 0 ? parts.join(" · ") : null;
  }
  /** Agents with no copy and nothing to say against a compared profile: one line for all of them. */
  let lacking = $derived(
    selected && inv
      ? inv.agents.filter((a) => !selected.agents.some((e) => e.agent === a.id) && !compareState(inv?.against ?? null, selected.kind, selected.name, a.id))
      : [],
  );
  let addable = $derived(selected ? lacking.filter((a) => shareChoice(selected, a.id) === "add") : []);
  let newest = $derived(selected ? newestAgent(selected) : null);
  const enabledWords = (on: boolean | null) => (on === null ? null : on ? "On" : "Off");

  import SkillDialog from "../components/SkillDialog.svelte";
  import { listen } from "@tauri-apps/api/event";
  let skillDialog = $state<"install" | "remove" | "adopt" | null>(null);

  onMount(() => {
    const off = listen("skills-finished", () => void load());
    void load();
    return () => { void off.then((stop) => stop()); };
  });
</script>

<section class="settings-section machine-section" aria-labelledby="machine-title">
  <div class="settings-head"><h2 id="machine-title">This machine</h2>
    {#if kind === "skill" && agentIds.length}
      <button onclick={() => skillDialog = "install"}>Install skill…</button>
    {/if}
  </div>
  {#if skillDialog}
    <SkillDialog mode={skillDialog} item={selected} agents={agentIds} onclose={() => skillDialog = null} />
  {/if}
  <p class="caption secondary lede">What each coding agent on this PC can use: skills, MCP servers and plugins.</p>
  {#if notice}
    <div class="banner notice" class:error={notice.failed} role="status">
      <span class="grow">{notice.text}</span>
      {#if notice.backupId}{@const id = notice.backupId}<button class="mini" disabled={undoing} onclick={() => undo(id)}>Undo</button>{/if}
      <button class="plain icon-btn" aria-label="Dismiss" title="Dismiss" onclick={() => (notice = null)}><Icon name="close" size={12} /></button>
    </div>
  {/if}

  <div class="tools">
    <div class="filter" role="group" aria-label="Show">
      {#each KINDS as k (k.kind)}
        <button class="seg" class:on={kind === k.kind} aria-pressed={kind === k.kind} onclick={() => { if (kind !== k.kind) { kind = k.kind; query = ""; } }}>
          {k.title}{#if inv}<span class="n">{rowsOf(inv, k.kind).length}</span>{/if}
        </button>
      {/each}
    </div>
    <label class="check caption">Only gaps <input type="checkbox" role="switch" class="switch" bind:checked={onlyGaps} /></label>
    <span class="spacer"></span>
    <label class="caption compare">Compare with
      <select value={against} disabled={profiles.length === 0} onchange={(e) => { against = e.currentTarget.value; void load(); }}>
        <option value="">None</option>
        {#each profiles as p (p)}<option value={p}>{p}</option>{/each}
      </select>
    </label>
    <button class="plain icon-btn" aria-label="Refresh coding agents" title="Refresh" disabled={loading} onclick={load}>
      <Icon name="refresh" spinning={loading} />
    </button>
  </div>
  {#if showSearch}
    <input class="search" type="search" placeholder="Search {searchNoun}" aria-label="Search {searchNoun}" bind:value={query} />
  {/if}

  {#if loading}
    <div class="skeleton" aria-busy="true">
      <p class="caption secondary" role="status">{against ? `Comparing with ${against}…` : "Reading the coding agents…"}</p>
      {#each [0, 1, 2, 3, 4] as i (i)}<div class="bone"></div>{/each}
    </div>
  {:else if error}
    <div class="banner error" role="alert">
      <span class="grow">{error}</span>
      <button class="mini" onclick={load}>Retry</button>
    </div>
  {:else if inv && inv.agents.length === 0}
    <p class="secondary empty">No coding agent found on this PC.</p>
  {:else if inv}
    <div class="layout" class:with-inspector={selected}>
      <div class="scroll">
        <table>
          <thead>
            <tr>
              <th scope="col" class="name-col">{kindTitle(kind)}</th>
              {#each inv.agents as a (a.id)}
                <th scope="col" class="agent-col">
                  <span class="head">{#if shareKind}<button class="plain col-btn" aria-haspopup="menu" aria-expanded={columnMenu?.agent === a.id} title="Share with {a.name}" onclick={(e) => openColumnMenu(e, a.id)}>{a.name}<span class="chev"><Icon name="chevronRight" size={10} /></span></button>{:else}{a.name}{/if}{#if a.error}<span class="warn" role="img" aria-label="Could not read some files: {a.error}" title={a.error}><Icon name="warning" size={12} /></span>{/if}</span>
                </th>
              {/each}
              {#if inv.against}
                <th scope="col" class="agent-col">{inv.against.profile}<span class="caption tertiary note">{coversNote}</span></th>
              {/if}
            </tr>
          </thead>
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <tbody onkeydown={rowKeys}>
            {#each rows as r (keyOf(r))}
              {@const cmp = compareSummary(inv.against, r.kind, r.name)}
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
              <tr class:selected={selectedKey === keyOf(r)} onclick={() => (selectedKey = selectedKey === keyOf(r) ? null : keyOf(r))}>
                <th scope="row" class="name-col">
                  <button class="plain row-btn truncate" data-key={keyOf(r)} aria-expanded={selectedKey === keyOf(r)} title={r.name}>{r.name}</button>
                </th>
                {#each inv.agents as a (a.id)}
                  <td class="agent-col">
                    {#if r.agents.length > 0}
                      {@const c = cell(r, a.id)}
                      <span class="cell {c.state}" role="img" aria-label={c.label} title={c.label}><Icon name={c.icon} size={14} /></span>
                    {/if}
                  </td>
                {/each}
                {#if inv.against}
                  <td class="caption cmp" class:warn={cmp?.warn}>{cmp?.text ?? ""}</td>
                {/if}
              </tr>
            {:else}
              <tr><td class="secondary" colspan={inv.agents.length + (inv.against ? 2 : 1)}>
                {query.trim() ? `Nothing matches “${query.trim()}”.` : onlyGaps ? "No gaps: every agent has the same copy." : `No ${kindTitle(kind).toLowerCase()} found.`}
                {#if query.trim()}<button class="mini" onclick={() => (query = "")}>Clear search</button>{/if}
              </td></tr>
            {/each}
          </tbody>
        </table>
      </div>

      {#if selected}
        <aside aria-label="{selected.name} details">
          <header>
            <div class="who">
              <strong class="truncate" title={selected.name}>{selected.name}</strong>
              <span class="caption secondary">{kindTitle(selected.kind).replace(/s$/, "")}{selected.origin ? ` · ${selected.origin}` : ""}</span>
            </div>
            <button class="plain icon-btn" aria-label="Close details" title="Close" onclick={() => (selectedKey = null)}><Icon name="close" size={12} /></button>
          </header>
          {#if selected.kind === "skill" && selected.agents.length && selected.agents.every((a) => ["own", "shared"].includes(a.via))}
            {@const item = selected}
            <section>
              {#if item.install}
                <h3>Install command</h3>
                <code style="overflow-wrap:anywhere;user-select:text">{item.install}</code>
                <div class="row">
                  <button onclick={() => navigator.clipboard.writeText(item.install!).catch((e) => store.fail(e, "Couldn't copy command"))}>Copy</button>
                  <button onclick={() => api.installStart({ skill: { update: item.name } }).catch((e) => store.fail(e, "Couldn't update skill"))}>Update</button>
                  <button onclick={() => skillDialog = "remove"}>Remove…</button>
                </div>
              {:else if !item.origin}
                <p>No recorded source</p>
                <button onclick={() => skillDialog = "adopt"}>Set source…</button>
              {/if}
            </section>
          {/if}
          {#if selected.agents.length === 0 && inv.against}
            <p class="caption secondary">Only in profile {inv.against.profile}, not on this PC.</p>
          {/if}
          {#each inv.agents.filter((x) => !lacking.includes(x)) as a (a.id)}
            {@const e = selected.agents.find((x) => x.agent === a.id)}
            {@const choice = shareChoice(selected, a.id)}
            {@const cmp = compareState(inv.against, selected.kind, selected.name, a.id)}
            <section>
              <h3>{a.name}</h3>
              {#if cmp && inv.against}<div class="row"><span class="secondary">In {inv.against.profile}</span><span class:warn={cmp === "differs" || cmp === "only-there"}>{COMPARE_WORDS[cmp]}</span></div>{/if}
              {#if !e}
                <p class="caption secondary">Does not have it.</p>
              {:else}
                <div class="row"><span class="secondary">Source</span><code class="truncate" title={e.source}>{e.source}</code></div>
                <div class="row"><span class="secondary">Via</span><span>{viaWords(e.via)}</span></div>
                {@const changed = changedWords(e)}
                {#if changed}<div class="row"><span class="secondary">Changed</span><span class:strong={newest === a.id}>{changed}{newest === a.id ? " · newest" : ""}</span></div>{/if}
                <div class="row"><span class="secondary">Status</span><span class:warn={e.status !== "ok"}>{STATUS_WORDS[e.status] ?? e.status}</span></div>
                {#if enabledWords(e.enabled)}<div class="row"><span class="secondary">Enabled</span><span>{enabledWords(e.enabled)}</span></div>{/if}
                {#if e.mcp}
                  <div class="row"><span class="secondary">Transport</span><span>{e.mcp.transport}</span></div>
                  {#if e.mcp.host}<div class="row"><span class="secondary">Host</span><code class="truncate" title={e.mcp.host}>{e.mcp.host}</code></div>
                  {:else if e.mcp.command}<div class="row"><span class="secondary">Command</span><code class="truncate" title={e.mcp.command}>{e.mcp.command}</code></div>{/if}
                  {#if e.mcp.envKeys.length > 0}<div class="row"><span class="secondary">Variables</span><code class="wrap">{e.mcp.envKeys.join(", ")}</code></div>{/if}
                {/if}
              {/if}
              {#if choice === "add"}
                <button class="mini act" onclick={() => share(a.id, [selected.name], false)}>Add to {a.name}</button>
              {:else if choice === "replace"}
                <button class="mini act" onclick={() => share(a.id, [selected.name], true)}>Replace {a.name}'s copy</button>
              {/if}
            </section>
          {/each}
          {#if lacking.length > 0}
            <section>
              <h3>Does not have it</h3>
              <p class="caption secondary">{lacking.map((a) => a.name).join(", ")}</p>
              {#if addable.length > 0}
                {@const name = selected.name}
                <span class="act"><MenuButton label="Add to…" align="start" sections={[{ heading: null, items: addable.map((a) => ({ label: `${a.name}…`, onpick: () => share(a.id, [name], false) })) }]} /></span>
              {/if}
            </section>
          {/if}
          {#if selected.shadowed.length > 0}
            <section>
              <h3>Not used (an earlier copy wins)</h3>
              {#each selected.shadowed as s (s.agent + s.source)}
                <div class="row"><span class="secondary">{nameOf(s.agent)}</span><code class="truncate" title={s.source}>{s.source}</code></div>
              {/each}
            </section>
          {/if}
        </aside>
      {/if}
    </div>
    <p class="caption secondary legend">
      {#each LEGEND as l (l.state)}<span class="key"><span class="cell {l.state}"><Icon name={l.icon} size={12} /></span>{l.words}</span>{/each}
    </p>
    {#if inv.notInstalled.length > 0}
      <p class="caption secondary">Not on this PC: {inv.notInstalled.map(agentName).join(", ")}</p>
    {/if}
  {/if}
</section>

{#if columnMenu}
  <ContextMenu sections={columnSections(columnMenu.agent)} x={columnMenu.x} y={columnMenu.y} label="Share with {nameOf(columnMenu.agent)}" onclose={closeColumnMenu} />
{/if}
{#if shareRequest}
  <AgentShareDialog request={shareRequest} onclose={() => (shareRequest = null)} onapplied={shared} />
{/if}

<style>
  .machine-section { margin-bottom: 28px; min-width: 0; }
  .lede { margin: 0 0 10px; }
  .tools { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin-bottom: 10px; }
  .spacer, .grow { flex: 1; min-width: 0; }
  .check, .compare { display: flex; align-items: center; gap: 6px; }
  .icon-btn { display: inline-flex; }
  .search { width: 100%; margin-bottom: 10px; }
  /* The segmented filter, as the provider filter atop Accounts. */
  .filter { display: inline-flex; flex-wrap: wrap; gap: 2px; padding: 2px; border-radius: 7px; background: var(--fill); }
  .seg { display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px; border-radius: 5px; font-size: 12px; font-weight: 500; color: var(--label-2); background: transparent; }
  .seg:hover:not(.on) { color: var(--label); }
  .seg.on { color: var(--label); background: var(--fill-strong); font-weight: 600; }
  .n { color: var(--label-2); font-variant-numeric: tabular-nums; }
  .empty { margin: 8px 0; }
  .banner { display: flex; align-items: center; gap: 8px; }
  /* The skeleton holds the table's place while the CLI reads (a compare can take ~10 s). */
  .skeleton { display: flex; flex-direction: column; gap: 10px; min-height: 220px; }
  .skeleton p { margin: 0; }
  .bone { height: 22px; border-radius: var(--radius-control); background: var(--fill); animation: pulse 1.2s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.5; } }
  .layout { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-items: start; }
  .layout.with-inspector { grid-template-columns: minmax(0, 1fr) minmax(220px, 260px); }
  /* The table scrolls inside its own box; the page never scrolls sideways. */
  .scroll { overflow-x: auto; min-width: 0; }
  table { border-collapse: collapse; width: 100%; }
  th, td { padding: 6px 8px 6px 0; border-top: 1px solid var(--separator); text-align: left; font-weight: normal; }
  thead th { border-top: none; font-size: 12px; color: var(--label-2); font-weight: 600; vertical-align: bottom; }
  /* The name column stays put while the agents scroll. */
  .name-col { position: sticky; left: 0; background: var(--bg); max-width: 200px; min-width: 120px; z-index: 1; }
  .agent-col { white-space: nowrap; min-width: 72px; }
  .head { display: inline-flex; align-items: center; gap: 4px; }
  .note { display: block; font-weight: normal; }
  tbody tr { cursor: default; }
  tbody tr:hover > * { background: color-mix(in srgb, var(--bg), var(--label) 4%); }
  tbody tr.selected > * { background: color-mix(in srgb, var(--bg), var(--cyan) 16%); }
  .row-btn { display: block; max-width: 200px; padding: 0; text-align: left; font-family: var(--font-mono); background: transparent; }
  .cell { display: inline-flex; }
  .cell.uses { color: var(--label); }
  .cell.none { color: var(--label-3); }
  .cell.differs { color: var(--amber-text); }
  .cell.off { color: var(--label-2); }
  .cell.problem, .cell.secret, .warn { color: var(--amber-text); }
  .cmp { min-width: 72px; max-width: 240px; }
  .cmp.warn { color: var(--amber-text); }
  .notice { margin-bottom: 10px; }
  .legend { display: flex; flex-wrap: wrap; gap: 4px 14px; margin: 8px 0 4px; }
  .key { display: inline-flex; align-items: center; gap: 4px; }
  .col-btn { display: inline-flex; align-items: center; gap: 4px; padding: 0; font: inherit; color: inherit; background: transparent; }
  .chev { display: inline-flex; transform: rotate(90deg); color: var(--label-3); }
  .act { align-self: flex-start; }
  .strong { font-weight: 600; }
  aside { padding: 14px; border-radius: var(--radius-card); background: var(--fill); display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  aside header { display: flex; align-items: flex-start; gap: 8px; }
  .who { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .who strong { font-size: 15px; font-weight: 600; }
  aside section { display: flex; flex-direction: column; gap: 6px; padding-top: 10px; border-top: 1px solid var(--separator); }
  aside h3 { margin: 0; font-size: 12px; font-weight: 600; color: var(--label-2); }
  aside p { margin: 0; }
  .row { display: flex; justify-content: space-between; gap: 8px; min-width: 0; }
  .row > :first-child { flex: none; }
  .row > :last-child { min-width: 0; text-align: right; }
  code { font-family: var(--font-mono); }
  code.wrap { overflow-wrap: anywhere; }
</style>
