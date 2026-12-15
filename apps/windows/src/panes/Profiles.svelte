<script lang="ts">
  // `haryx ai profile`: This machine (every coding agent's skills, MCP servers and plugins, in
  // AgentInventory), then saved profiles of the Claude Code setup, the inventory of the selected one
  // (default = the live .claude), and inline forms for save, export, import, apply (dry-run plan
  // first) and diff. Last, the profiles kept on the HaryX server (`haryx sync profile …`), as on macOS.
  import { onMount, untrack } from "svelte";
  import { ask, open, save } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { describeError } from "../lib/errors";
  import { store } from "../lib/store.svelte";
  import { haryxAccount as acct } from "../lib/haryx.svelte";
  import { openPane } from "../lib/nav";
  import {
    canExport, exportArgs, MIN_PASSPHRASE, parseServerList, saveArgs, SERVER_LIMIT, serverArgs, serverCountText, uploadBlocked,
    type ProfileParts, type ServerProfile,
  } from "../lib/profiles";
  import { bytesText, hookSummary, relativeTime, tildePath } from "../lib/text";
  import Icon from "../components/Icon.svelte";
  import MenuButton, { type MenuSection } from "../components/MenuButton.svelte";
  import Disclosure from "../components/Disclosure.svelte";
  import Setting from "../components/Setting.svelte";
  import SettingSwitch from "../components/SettingSwitch.svelte";
  import AgentInventory from "./AgentInventory.svelte";

  interface Summary { name: string; created_at: string; total_bytes: number; secrets: string; plugins: string; has_credentials: boolean; source_os: string; last_applied: boolean }
  interface Item { category: string; id: string; kind: string; size: number; files: number; status: string; detail: string[] }
  interface PlanEntry { category: string; id: string; action: string; note: string | null; needs_secret: string[] }
  interface Plan { entries: PlanEntry[]; runs_code: string[]; missing_requires: string[]; warnings: string[] }
  interface DiffItem { category: string; id: string; state: string }
  type Mode = "view" | "save" | "export" | "import" | "apply" | "diff";

  const DEFAULT = "default";
  const CATEGORIES: [string, string, boolean][] = [
    ["settings", "Settings", true], ["hooks", "Hooks", true], ["skills", "Skills", true], ["agents", "Agents", true],
    ["commands", "Commands", true], ["rules", "Rules", true], ["output-styles", "Output styles", true],
    ["plugins", "Plugins", true], ["mcps", "MCP servers", true], ["memory", "Memory (CLAUDE.md)", true],
    ["other", "Other files", true], ["history", "History", true], ["credentials", "Credentials", false],
    ["signed", "Signed files", false], ["claude-json", "Whole .claude.json", false], ["cache", "Caches", false],
  ];
  const CHANGES = ["add", "update", "merge", "remove"];
  const FILTER = [{ name: "HaryX profile", extensions: ["haryx-profile"] }];
  const MODE_TITLE: Record<Mode, string> = {
    view: "",
    save: "Save snapshot",
    export: "Export profile",
    import: "Import profile",
    apply: "Apply profile",
    diff: "Compare with live .claude",
  };

  let profiles = $state<Summary[]>([]);
  let showingProfiles = $state(false);
  let selected = $state(DEFAULT);
  let items = $state<Item[] | null>(null);
  let loadError = $state<string | null>(null);
  let loading = $state(false);
  let mode = $state<Mode>("view");
  // Save / export options (CLI defaults).
  let name = $state("");
  let force = $state(false);
  let history = $state(true);
  let bundle = $state(false);
  let credentials = $state(false);
  let claudeJson = $state(false);
  let signed = $state(false);
  let cache = $state(false);
  let dirs = $state<string[]>([]);
  // Export only: redact or encrypt secrets; the passphrase goes to haryx in its environment, never kept.
  let encryptExport = $state(false);
  let exportPass = $state("");
  let exportAgain = $state("");
  let importPath = $state("");
  // Apply / diff.
  let prune = $state(false);
  let plan = $state<Plan | null>(null);
  let diff = $state<DiffItem[] | null>(null);
  let sideError = $state<string | null>(null);
  // On the server: null until first read.
  let server = $state<ServerProfile[] | null>(null);
  let serverError = $state<string | null>(null);
  let serverLoading = $state(false);

  let summary = $derived(profiles.find((p) => p.name === selected) ?? null);
  let groups = $derived(
    CATEGORIES.map(([c, title, on]) => {
      const list = (items ?? []).filter((i) => i.category === c);
      const size = list.reduce((n, i) => n + (i.files > 0 ? i.size : 0), 0);
      return { c, title: on ? title : `${title} (opt-in)`, list, size, problems: list.filter((i) => i.status !== "ok").length };
    }).filter((g) => g.list.length > 0),
  );
  /** The last apply has a backup to restore: some profile is marked last applied. */
  let canUndo = $derived(profiles.some((p) => p.last_applied));
  let changes = $derived(plan?.entries.filter((e) => CHANGES.includes(e.action)) ?? []);
  let encrypted = $derived(summary?.secrets === "encrypt");
  /** Opens an encrypted profile; passed to the CLI in its environment only, never kept. */
  let passphrase = $state("");
  let nameOk = $derived(/^[A-Za-z0-9_-][A-Za-z0-9._-]{0,63}$/.test(name) && name !== DEFAULT);

  const titleOf = (c: string) => CATEGORIES.find(([n]) => n === c)?.[1] ?? c;
  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const bytes = bytesText;
  let parts = $derived<ProfileParts>({ history, bundle, credentials, claudeJson, signed, cache, dirs });
  let exportOk = $derived(canExport(parts, encryptExport, exportPass, exportAgain));

  async function reload() {
    loading = true;
    try {
      profiles = (await api.json<{ profiles: Summary[] }>(["ai", "profile", "list", "--json"])).profiles;
      if (selected !== DEFAULT && !profiles.some((p) => p.name === selected)) selected = DEFAULT;
      items = (await api.json<{ items: Item[] }>(["ai", "profile", "show", selected, "--json"])).items;
      loadError = null;
    } catch (e) {
      loadError = describeError(e, "Couldn't read the profile").text;
    } finally {
      loading = false;
    }
  }

  function select(n: string) {
    selected = n;
    mode = "view";
    void reload();
  }

  function start(m: Mode) {
    mode = m;
    sideError = null;
    force = false;
    if (m === "save") name = "";
    if (m === "apply") void loadPlan();
    if (m === "diff") void loadDiff();
  }

  async function loadPlan() {
    plan = null;
    try {
      plan = await api.json<Plan>(["ai", "profile", "apply", selected, "--dry-run", "--json", ...(prune ? ["--prune"] : []), ...(history ? [] : ["--no-history"])]);
      sideError = null;
    } catch (e) { sideError = describeError(e, "Couldn't plan the apply").text; }
  }

  async function loadDiff() {
    diff = null;
    try {
      diff = (await api.json<{ items: DiffItem[] }>(["ai", "profile", "diff", selected, "--json"])).items;
      sideError = null;
    } catch (e) { sideError = describeError(e, "Couldn't compare the profile").text; }
  }

  async function addDir() {
    try {
      const d = await open({ directory: true, multiple: false });
      if (typeof d === "string" && !dirs.includes(d)) dirs = [...dirs, d];
    } catch (e) { store.fail(e, "Couldn't add the folder"); }
  }

  async function saveProfile() {
    const n = name;
    if (await store.run("Saving profile", saveArgs(n, parts, force), { success: `Saved profile '${n}'` })) select(n);
  }

  async function exportProfile() {
    try {
      const path = await save({ defaultPath: `${selected}-${new Date().toISOString().slice(0, 10)}.haryx-profile`, filters: FILTER });
      if (!path) return;
      const ok = await store.run("Exporting profile", exportArgs(selected, path, parts, encryptExport), {
        success: `Exported to ${fileName(path)}`,
        passphrase: encryptExport ? exportPass : undefined,
      });
      if (ok) {
        exportPass = "";
        exportAgain = "";
        mode = "view";
      }
    } catch (e) { store.fail(e, "Couldn't export the profile"); }
  }

  async function pickImport() {
    try {
      const path = await open({ multiple: false, directory: false, filters: FILTER });
      if (typeof path !== "string") return;
      importPath = path;
      const base = fileName(path).replace(/\.haryx-profile$/, "").replace(/[^A-Za-z0-9._-]/g, "-");
      name = base && base !== DEFAULT && !base.startsWith(".") ? base.slice(0, 64) : "imported";
      start("import");
    } catch (e) { store.fail(e, "Couldn't open the profile file"); }
  }

  async function importProfile() {
    const n = name;
    if (!(await store.run("Importing profile", ["ai", "profile", "import", n, importPath, ...(force ? ["--force"] : [])], { success: `Imported '${n}'. Review the plan before applying.` }))) return;
    selected = n;
    await reload();
    start("apply");
  }

  async function applyProfile() {
    const ok = await ask(`Apply '${selected}' to your live .claude? ${changes.length} change(s). A backup is made first; Undo last apply restores it.`, { title: "Apply profile", kind: "warning", okLabel: "Apply", cancelLabel: "Cancel" });
    if (!ok) return;
    if (await store.run("Applying profile", ["ai", "profile", "apply", selected, "--yes", ...(prune ? ["--prune"] : []), ...(history ? [] : ["--no-history"])], { success: `Applied '${selected}'`, passphrase: encrypted ? passphrase : undefined })) {
      passphrase = "";
      mode = "view";
      await reload();
    }
  }

  async function deleteProfile() {
    const ok = await ask(`Delete profile '${selected}'? The saved copy is removed. Your live .claude is not touched.`, { title: "Delete profile", kind: "warning", okLabel: "Delete", cancelLabel: "Cancel" });
    if (ok && (await store.run("Deleting profile", ["ai", "profile", "delete", selected, "--yes"], { success: `Deleted profile '${selected}'` }))) select(DEFAULT);
  }

  async function rollback() {
    const ok = await ask("Undo the last apply? Files and settings it changed are restored. Installed plugins and imported accounts stay.", { title: "Undo last apply", kind: "warning", okLabel: "Restore backup", cancelLabel: "Cancel" });
    if (ok && (await store.run("Restoring backup", ["ai", "profile", "rollback"]))) await reload();
  }

  async function loadServer() {
    if (!acct.unlocked) return;
    serverLoading = true;
    try {
      const r = parseServerList(await api.haryx(serverArgs.list()));
      if ("error" in r) serverError = r.error;
      else {
        server = r.profiles;
        serverError = null;
      }
    } catch (e) {
      serverError = describeError(e, "Couldn't read the profiles on the server").text;
    } finally {
      serverLoading = false;
    }
  }

  /** Why the selected profile cannot be uploaded now (the server is full), or null. */
  let blocked = $derived(uploadBlocked(selected, server ?? []));

  async function upload() {
    const n = selected;
    if (await store.run("Uploading profile", serverArgs.push(n), { success: `Uploaded '${n}' to the server` })) await loadServer();
  }

  async function getProfile(p: ServerProfile) {
    const replace = profiles.some((s) => s.name === p.name);
    if (replace) {
      const ok = await ask(`Replace saved profile '${p.name}'? The saved copy on this PC is replaced with the one from the server. Your live .claude is not touched.`, { title: "Replace saved profile", kind: "warning", okLabel: "Replace", cancelLabel: "Cancel" });
      if (!ok) return;
    }
    if (await store.run("Getting profile", serverArgs.pull(p.name, replace), { success: `Got '${p.name}' from the server. Review it, then Apply.` })) select(p.name);
  }

  async function removeFromServer(p: ServerProfile) {
    const ok = await ask(`Remove '${p.name}' from the server? Only the server's copy is removed. Saved profiles on this PC stay.`, { title: "Remove from server", kind: "warning", okLabel: "Remove", cancelLabel: "Cancel" });
    if (ok && (await store.run("Removing profile from the server", serverArgs.remove(p.name), { success: `Removed '${p.name}' from the server` }))) await loadServer();
  }

  // Read the server's list once sync is unlocked (at open, or after unlocking in Account & sync).
  $effect(() => {
    if (acct.unlocked) untrack(() => void loadServer());
  });

  /** Less-used profile actions, in one menu so the bar keeps to the everyday ones. Upload only when it
   *  can work: signed in and unlocked (On the server says how otherwise). */
  let moreMenu = $derived<MenuSection[]>([
    {
      heading: null,
      items: [
        ...(acct.unlocked
          ? [{ label: "Upload to sync", detail: blocked ?? undefined, disabled: blocked != null || !!store.busy, onpick: upload }]
          : []),
        { label: "Delete profile…", onpick: deleteProfile, danger: true },
      ],
    },
  ]);

  /** A detail line for display: hook commands shortened, the home folder as ~ (the full line is the tooltip). */
  function detailText(line: string): string {
    const hook = /^hook:\s*(.*)$/.exec(line);
    return hook ? `hook: ${hookSummary(hook[1] ?? "")}` : tildePath(line);
  }

  /** An item's detail lines as shown: lines that read the same once shortened become one, with ×N. */
  function detailRows(lines: string[]): { text: string; full: string; count: number }[] {
    const rows = new Map<string, { text: string; full: string; count: number }>();
    for (const line of lines) {
      const text = detailText(line);
      const row = rows.get(text);
      rows.set(text, row ? { ...row, full: `${row.full}\n${line}`, count: row.count + 1 } : { text, full: line, count: 1 });
    }
    return [...rows.values()];
  }

  onMount(() => {
    void acct.init();
    void reload();
  });
</script>

<div class="views" role="group" aria-label="Setup view">
  <button aria-pressed={!showingProfiles} onclick={() => showingProfiles = false}>This machine</button>
  <button aria-pressed={showingProfiles} onclick={() => showingProfiles = true}>Saved profiles ({profiles.length})</button>
</div>

<div hidden={showingProfiles}>
  <AgentInventory profiles={profiles.map((p) => p.name)} />
</div>

<div hidden={!showingProfiles}>
<div class="saved-head">
  <h2>Saved profiles</h2>
  <p class="caption secondary">Save your Claude Code setup to restore it later or move it to another PC.</p>
</div>

{#if !profiles.length && !loading && !loadError && mode === "view"}
  <p class="intro">Save a snapshot of your settings, hooks, MCP servers and plugins, or import a profile from another PC.</p>
{/if}

<div class="bar">
  <button class:primary={mode === "view" && selected === DEFAULT} onclick={() => start("save")}>Save snapshot…</button>
  <button onclick={pickImport}>Import…</button>
  <button onclick={() => start("export")}>Export…</button>
  <span class="spacer"></span>
  <button class="plain icon-btn" aria-label="Refresh profiles" title="Refresh" disabled={loading || serverLoading} onclick={() => { void reload(); void loadServer(); }}>
    <Icon name="refresh" spinning={loading || serverLoading} />
  </button>
</div>

<div class="bar">
  <label for="profile-pick">Viewing</label>
  <select id="profile-pick" disabled={loading} value={selected} onchange={(e) => select(e.currentTarget.value)}>
    <option value={DEFAULT}>Live setup (.claude)</option>
    {#each profiles as p (p.name)}<option value={p.name}>{p.name}{p.last_applied ? " (last applied)" : ""}</option>{/each}
  </select>
  <span class="spacer"></span>
  {#if canUndo}<button onclick={rollback}>Undo last apply</button>{/if}
  {#if selected !== DEFAULT}
    <button onclick={() => start("diff")}>Compare…</button>
    <button class:primary={mode === "view"} onclick={() => start("apply")}>Apply…</button>
    <MenuButton sections={moreMenu} plain ariaLabel="More profile actions" title="More"><Icon name="more" /></MenuButton>
  {/if}
</div>

{#if summary}
  <p class="caption secondary">{bytes(summary.total_bytes)} · from {summary.source_os} · secrets {summary.secrets}{summary.has_credentials ? " · credentials" : ""}</p>
{/if}

{#if mode !== "view"}
  <div class="action" role="group" aria-labelledby="pf-action-title">
    <section class="settings-section">
      <div class="settings-head"><h2 id="pf-action-title">{MODE_TITLE[mode]}</h2></div>
      {#if mode === "save" || mode === "import"}
        <Setting label={mode === "save" ? "Name" : `Save ${fileName(importPath)} as`} for="pf-name">
          <input id="pf-name" bind:value={name} placeholder="work" aria-invalid={!nameOk} />
        </Setting>
        <SettingSwitch label="Replace a profile with this name" checked={force} onchange={(on) => (force = on)} />
        {#if mode === "import"}<p class="settings-note">Importing only stores the profile. You review what it changes before anything is applied.</p>{/if}
      {/if}
      {#if mode === "export"}
        <Setting label="Secrets" for="pf-secrets">
          <select id="pf-secrets" bind:value={encryptExport}>
            <option value={false}>Redact (set them again on the other machine)</option>
            <option value={true}>Encrypt with a passphrase</option>
          </select>
        </Setting>
        {#if encryptExport}
          <Setting label="Passphrase" caption="{MIN_PASSPHRASE}+ characters" for="pf-pass" indent>
            <input id="pf-pass" type="password" bind:value={exportPass} autocomplete="off" />
          </Setting>
          <Setting label="Again" for="pf-pass2" indent>
            <input id="pf-pass2" type="password" bind:value={exportAgain} autocomplete="off" aria-invalid={exportAgain.length > 0 && exportAgain !== exportPass} />
          </Setting>
        {/if}
        <p class="settings-note">API keys and tokens found in MCP servers, settings and history never leave in plain text.</p>
      {/if}
      {#if mode === "apply"}
        <SettingSwitch label="Include history" checked={history} onchange={(on) => { history = on; void loadPlan(); }} />
        <SettingSwitch
          label="Remove local items the profile does not have"
          caption="History is always kept"
          checked={prune}
          onchange={(on) => { prune = on; void loadPlan(); }}
        />
        {#if encrypted}
          <Setting label="Passphrase" caption="This profile's secrets are encrypted. The passphrase goes to haryx for this apply only." for="pf-apply-pass">
            <input id="pf-apply-pass" type="password" bind:value={passphrase} autocomplete="off" aria-label="Profile passphrase" />
          </Setting>
        {/if}
      {/if}
    </section>

    {#if mode === "save" || mode === "export"}
      <section class="settings-section" aria-labelledby="pf-include-title">
        <div class="settings-head"><h2 id="pf-include-title">Include</h2></div>
        <SettingSwitch label="History" caption="Conversations, prompt history, checkpoints" checked={history} onchange={(on) => (history = on)} />
        <SettingSwitch label="Plugin files" caption="Otherwise only names, reinstalled on apply" checked={bundle} onchange={(on) => (bundle = on)} />
        <SettingSwitch
          label="Accounts and logins"
          caption={mode === "export" ? "Needs encryption" : null}
          checked={credentials}
          onchange={(on) => (credentials = on)}
        />
        <Disclosure storageKey="haryx.profilesAdvanced">
          <SettingSwitch label="Whole .claude.json" caption="Identity, folder trust" checked={claudeJson} onchange={(on) => (claudeJson = on)} />
          <SettingSwitch label="Anthropic-signed files" caption="Policy limits, remote settings" checked={signed} onchange={(on) => (signed = on)} />
          <SettingSwitch label="Caches" checked={cache} onchange={(on) => (cache = on)} />
        </Disclosure>
        {#each dirs as d (d)}
          <div class="setting">
            <code class="setting-words truncate" title={d}>{d}</code>
            <span class="setting-control">
              <button class="plain icon-btn" aria-label="Remove folder {d}" onclick={() => (dirs = dirs.filter((x) => x !== d))}><Icon name="close" size={12} /></button>
            </span>
          </div>
        {/each}
        <div class="setting-actions"><button onclick={addDir}>Add folder…</button></div>
        {#if mode === "export" && credentials}<p class="settings-note warn">Logins rotate: using one login on two machines can sign the other out (fix with Sign in again).</p>{/if}
      </section>
    {/if}

    {#if mode === "apply"}
      <section class="settings-section" aria-labelledby="pf-plan-title">
        <div class="settings-head"><h2 id="pf-plan-title">Changes</h2></div>
        {#if sideError}<div class="banner error" role="alert">{sideError}</div>
        {:else if !plan}<p class="secondary" role="status">Planning…</p>
        {:else}
          {#if plan.runs_code.length > 0}<div class="banner error"><strong>Installs code that runs on this PC</strong>{#each plan.runs_code as c (c)}<div><code>{c}</code></div>{/each}</div>{/if}
          {#if plan.missing_requires.length > 0}<p class="warn">Not installed here: {plan.missing_requires.join(", ")}</p>{/if}
          {#each plan.warnings as w (w)}<p class="warn">{w}</p>{/each}
          <p class="caption secondary">{changes.length} change(s), {plan.entries.length - changes.length} unchanged. A backup is made first.</p>
          <table>
            <tbody>
              {#each changes as e (e.category + e.id)}
                <tr><td class="act" class:remove={e.action === "remove"}>{e.action}</td><td class="tertiary">{titleOf(e.category)}</td><td><code class="truncate">{e.id}</code></td>
                  <td class="caption">{e.needs_secret.length ? `needs ${e.needs_secret.join(", ")}` : (e.note ?? "")}</td></tr>
              {:else}<tr><td class="secondary">Nothing to change.</td></tr>{/each}
            </tbody>
          </table>
        {/if}
      </section>
    {/if}
    {#if mode === "diff"}
      <section class="settings-section">
        {#if sideError}<div class="banner error" role="alert">{sideError}</div>
        {:else if !diff}<p class="secondary" role="status">Comparing…</p>
        {:else}
          <p class="caption secondary">'{selected}' compared with the live .claude: {diff.filter((d) => d.state === "same").length} the same.</p>
          <table><tbody>
            {#each diff.filter((d) => d.state !== "same") as d (d.category + d.id)}
              <tr><td class="act">{d.state === "only-left" ? `only in ${selected}` : d.state === "only-right" ? "only live" : d.state}</td><td class="tertiary">{titleOf(d.category)}</td><td><code class="truncate">{d.id}</code></td></tr>
            {:else}<tr><td class="secondary">No differences.</td></tr>{/each}
          </tbody></table>
        {/if}
      </section>
    {/if}
    <div class="setting-actions end">
      <button onclick={() => (mode = "view")}>{mode === "diff" ? "Close" : "Cancel"}</button>
      {#if mode === "save"}<button class="primary" disabled={!nameOk || !!store.busy} onclick={saveProfile}>Save</button>{/if}
      {#if mode === "import"}<button class="primary" disabled={!nameOk || !!store.busy} onclick={importProfile}>Import</button>{/if}
      {#if mode === "export"}<button class="primary" disabled={!exportOk || !!store.busy} onclick={exportProfile}>Export…</button>{/if}
      {#if mode === "apply"}<button class="primary" disabled={changes.length === 0 || (encrypted && passphrase.length === 0) || !!store.busy} onclick={applyProfile}>Apply</button>{/if}
    </div>
  </div>
{/if}

{#if loading}
  <p class="secondary" role="status">Reading profile…</p>
{:else if loadError}
  <div class="banner error" role="alert">Could not read the profile: {loadError}</div>
{:else if !items}
  <p class="secondary" role="status">Loading…</p>
{:else if groups.length === 0}
  <p class="secondary">No items in this setup.</p>
{:else}
  {#each groups as g (g.c)}
    <details class="group" open={g.problems > 0}>
      <summary>
        <span class="chevron" aria-hidden="true"><Icon name="chevronRight" size={12} /></span>
        <span class="grow">{g.title}</span>
        {#if g.problems > 0}<span class="badge amber">{g.problems} need attention</span>{/if}
        <span class="caption">{g.list.length} item{g.list.length === 1 ? "" : "s"}{g.size > 0 ? ` · ${bytes(g.size)}` : ""}</span>
      </summary>
      {#each g.list as it (it.id)}
        <div class="item">
          <div class="line"><code class="truncate grow" title={it.id}>{it.id}</code>
            {#if it.status !== "ok"}<span class="badge" class:broken={it.status === "broken"} class:amber={it.status !== "broken"}>{it.status}</span>{/if}
            {#if it.files > 0}<span class="caption">{bytes(it.size)} · {it.files} file{it.files === 1 ? "" : "s"}</span>{/if}
          </div>
          {#each detailRows(it.detail) as row, i (i)}<div class="caption detail truncate" title={row.full}><code>{row.text}</code>{#if row.count > 1} ×{row.count}{/if}</div>{/each}
        </div>
      {/each}
    </details>
  {/each}
{/if}

<section class="settings-section server" aria-labelledby="pf-server-title">
  <div class="settings-head"><h2 id="pf-server-title">On the server</h2></div>
  <p class="caption secondary">
    Encrypted with your sync key; secrets redacted, history left out.{#if acct.unlocked && server}{" "}{serverCountText(server)}{/if}
  </p>
  {#if !acct.signedIn}
    <p class="secondary">Sign in to HaryX to keep up to {SERVER_LIMIT} saved profiles on the server and get them on another machine.</p>
    <div class="setting-actions"><button onclick={() => openPane("account")}>Account &amp; sync…</button></div>
  {:else if !acct.unlocked}
    <p class="secondary">Unlock sync first. Profiles on the server are encrypted with your sync key.</p>
    <div class="setting-actions"><button onclick={() => openPane("account")}>Account &amp; sync…</button></div>
  {:else if serverError}
    <div class="banner error" role="alert">{serverError}</div>
  {:else if !server}
    <p class="secondary" role="status">Loading…</p>
  {:else}
    {#each server as p (p.name)}
      <div class="item line">
        <div class="grow">
          <div class="truncate" title={p.name}>{p.name}</div>
          <div class="caption" title={new Date(p.pushedAt * 1000).toLocaleString()}>{bytes(p.bytes)} · uploaded {relativeTime(p.pushedAt * 1000, Date.now())}</div>
        </div>
        <button disabled={!!store.busy} title="Download it as a saved profile. Nothing is applied." onclick={() => getProfile(p)}>Get</button>
        <button class="destructive" disabled={!!store.busy} title="Remove it from the server" onclick={() => removeFromServer(p)}>Remove…</button>
      </div>
    {:else}
      <p class="secondary">No profiles on the server yet. Pick a saved profile above and choose Upload to sync from its More menu.</p>
    {/each}
  {/if}
</section>

</div>

<style>
  .views { display: flex; gap: 2px; padding: 2px; margin-bottom: 20px; background: var(--fill); border-radius: 7px; }
  .views button { flex: 1; background: transparent; color: var(--label-2); border-radius: 5px; }
  .views button:hover { color: var(--label); }
  .views button[aria-pressed="true"] { color: var(--label); background: var(--fill-strong); font-weight: 600; }
  #profile-pick { max-width: 100%; min-width: 0; }
  .bar, .line { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .bar { flex-wrap: wrap; margin-bottom: 10px; }
  .saved-head h2 { margin: 0 0 2px; font: 600 14px/1.3 var(--font-body); }
  .saved-head p { margin: 0 0 10px; }
  .spacer, .grow { flex: 1; min-width: 0; }
  .end { justify-content: flex-end; }
  /* The open form sits between the picker and the inventory, as settings sections (no card). */
  .action { margin: 18px 0 28px; }
  .action > .setting-actions { justify-content: flex-end; margin-top: 16px; }
  .action p { margin: 0; }
  .action .settings-section > p:not(.settings-note) { margin: 4px 0 8px; }
  .intro { margin: 8px 0 14px; max-width: 72ch; }
  .server { margin-top: 28px; }
  .server > p { margin: 0 0 8px; }
  code { font-family: var(--font-mono); }
  table { width: 100%; border-collapse: collapse; table-layout: fixed; }
  td { padding: 4px 6px 4px 0; border-top: 1px solid var(--separator); }
  .act { width: 110px; font-weight: 600; }
  .icon-btn { display: inline-flex; }
  .act.remove { color: var(--red); }
  .warn { color: var(--amber-text); }
  .setting code.setting-words { display: block; }
  .group { border-top: 1px solid var(--separator); }
  .group summary { display: flex; align-items: center; gap: 8px; padding: 8px 0; font-weight: 600; cursor: pointer; }
  .group summary .caption { font-weight: normal; }
  .group summary { list-style: none; }
  .group summary::-webkit-details-marker { display: none; }
  .chevron { display: inline-flex; transition: transform 120ms ease-out; }
  .group[open] .chevron { transform: rotate(90deg); }
  @media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
  .item { padding: 5px 0; border-top: 1px solid var(--separator); }
  .detail { padding-left: 16px; }
  .badge.broken { color: var(--red); background: color-mix(in srgb, var(--red) 18%, transparent); }
  .badge.amber { color: var(--amber-text); background: color-mix(in srgb, var(--amber) 18%, transparent); }
</style>
