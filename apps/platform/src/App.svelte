<script lang="ts">
  // The console shell: a fixed sidebar (sections, Jump to, the account used last, you) and the
  // section in a scrolling column beside it. On phones the sidebar is a drawer under a top bar.
  import { onMount, tick } from "svelte";
  import MenuIcon from "@lucide/svelte/icons/menu";
  import SearchIcon from "@lucide/svelte/icons/search";
  import * as Sheet from "$lib/components/ui/sheet/index.js";
  import { auth } from "./lib/auth.svelte";
  import { clock } from "./lib/clock.svelte";
  import { overview } from "./lib/overview";
  import { SECTIONS, sectionFromHash, type SectionId } from "./lib/sections";
  import { vault } from "./lib/vault.svelte";
  import Sidebar from "./components/shell/Sidebar.svelte";
  import ThemeMenu from "./components/shell/ThemeMenu.svelte";
  import Wordmark from "./components/brand/Wordmark.svelte";
  import WeekTideLine from "./components/brand/WeekTideLine.svelte";
  import { reveal } from "./lib/motion";
  import AccountSheet from "./components/AccountSheet.svelte";
  import CommandMenu from "./components/CommandMenu.svelte";
  import Overview from "./views/Overview.svelte";
  import Accounts from "./views/Accounts.svelte";
  import Usage from "./views/Usage.svelte";
  import Profiles from "./views/Profiles.svelte";
  import Machines from "./views/Machines.svelte";
  import Team from "./views/Team.svelte";
  import Join from "./views/Join.svelte";
  import { isJoinPath, parseJoinLink, type JoinTarget } from "./lib/teams";
  import Privacy from "./views/Privacy.svelte";
  import SignedOut from "./views/SignedOut.svelte";
  import Starting from "./views/Starting.svelte";

  let current = $state<SectionId>(sectionFromHash(location.hash));
  // A join link (`/platform/join/<code>`, `?invite=<id>`) opens the join landing instead of the
  // console; the path and query survive sign-in (auth.signIn keeps them in the redirect).
  const base = import.meta.env.BASE_URL;
  let joining = $state(isJoinPath(location.pathname, base) || new URLSearchParams(location.search).has("invite"));
  const joinTarget: JoinTarget | null = parseJoinLink(location.pathname, location.search, base);
  function leaveJoin() {
    history.replaceState(null, "", `${base}#team`);
    joining = false;
    current = "team";
  }
  let openId = $state<string | null>(null);
  let searching = $state(false);
  let drawer = $state(false);
  let heading = $state<HTMLHeadingElement>();

  const view = $derived(vault.synced ? overview(vault.synced, clock.now) : null);
  const opened = $derived(view?.accounts.find((a) => a.id === openId) ?? null);
  const active = $derived(SECTIONS.find((s) => s.id === current)!);
  const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);
  const count = $derived(current === "accounts" && view ? view.accounts.length : null);

  /** What each page is for, under its title. */
  const LEDE: Record<SectionId, string> = {
    overview: "The account you used last and how every account filled this week. Readings are the newest your machines synced, not live.",
    accounts: "Every account of every tool on your machines, with Claude's newest 5-hour and week readings.",
    usage: "Tokens each account used, by month, added up across your machines.",
    profiles: "Setup profiles saved from the HaryX app, to apply on another machine.",
    team: "Share accounts with the people you work with.",
    machines: "The Macs and PCs signed in to HaryX with this account.",
    privacy: "What HaryX keeps for you, what you allowed, and your data.",
  };

  $effect(() => {
    document.title = joining ? "Join a team · HaryX" : `${active.label} · HaryX`;
  });

  onMount(() => {
    const stop = vault.track();
    const onHash = async () => {
      current = sectionFromHash(location.hash);
      drawer = false;
      await tick();
      document.getElementById("main")?.scrollTo({ top: 0 });
      heading?.focus({ preventScroll: true });
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === "k" && (e.metaKey || e.ctrlKey) && auth.status === "signedIn") {
        e.preventDefault();
        searching = !searching;
      }
    };
    addEventListener("hashchange", onHash);
    addEventListener("keydown", onKey);
    void auth.init();
    return () => {
      stop();
      removeEventListener("hashchange", onHash);
      removeEventListener("keydown", onKey);
    };
  });

  $effect(() => {
    if (auth.status !== "signedIn") return;
    void vault.loadConsents().then(() => vault.loadMachines());
  });

  const openAccount = (id: string) => {
    drawer = false;
    openId = id;
  };
</script>

{#if auth.status === "starting"}
  <Starting />
{:else if auth.status === "signedOut" || auth.status === "failed"}
  <SignedOut {joining} failed={auth.status === "failed"} onSignIn={auth.signIn} onRetry={() => location.reload() /* keycloak-js initialises once per page */} />
{:else if joining}
  <Join target={joinTarget} onDone={leaveJoin} />
{:else}
  <a href="#main" class="bg-panel text-ink sr-only z-50 rounded-xl px-4 py-2 focus:not-sr-only focus:fixed focus:top-3 focus:left-3">Skip to content</a>

  <div class="bg-rail flex h-dvh overflow-hidden">
    <aside class="hidden w-[248px] shrink-0 lg:block" aria-label="HaryX">
      <Sidebar {current} {view} {isMac} onSearch={() => (searching = true)} onOpenAccount={openAccount} />
    </aside>

    <div class="flex min-w-0 flex-1 flex-col lg:py-2 lg:pr-2">
      <!-- Phones: a top bar with the drawer and Jump to. -->
      <header class="bg-rail flex h-14 shrink-0 items-center justify-between gap-3 px-3 lg:hidden">
        <button class="text-ink-2 hover:text-ink hover:bg-panel grid size-10 place-items-center rounded-xl" onclick={() => (drawer = true)} aria-label="Open navigation">
          <MenuIcon class="size-5" aria-hidden="true" />
        </button>
        <a href="https://haryx.wecoap.com" class="text-ink text-[16px] no-underline" aria-label="HaryX home page"><Wordmark /></a>
<div class="flex items-center">
          <ThemeMenu />
        <button class="text-ink-2 hover:text-ink hover:bg-panel grid size-10 place-items-center rounded-xl" onclick={() => (searching = true)} aria-label="Jump to">
          <SearchIcon class="size-5" aria-hidden="true" />
        </button>
        </div>
      </header>

      <main id="main" class="bg-background lg:border-panel-edge relative min-h-0 flex-1 overflow-y-auto lg:rounded-3xl lg:border" tabindex="-1">
        {#key current}
        <div class="mx-auto w-full max-w-[1320px] px-4 pt-6 pb-16 sm:px-8 sm:pt-9 lg:px-10" use:reveal>
          <div class="relative mb-6 sm:mb-8" data-reveal>
            <h1 bind:this={heading} tabindex="-1" class="figure text-[clamp(1.75rem,2.6vw,2.25rem)] leading-tight outline-none">
              {active.label}{#if count !== null}<span class="text-ink-3 ml-2.5">{count}</span>{/if}
            </h1>
            <p class="text-ink-2 mt-1.5 max-w-2xl text-[15px]">{LEDE[current]}</p>
            {#if current === "overview" && view?.lastUsed && view.lastUsed.week.length >= 2}
              <div class="pointer-events-none mt-5 h-5" aria-hidden="true"><WeekTideLine points={view.lastUsed.week} /></div>
            {/if}
          </div>

          {#if current === "overview"}
            <Overview {view} onOpen={openAccount} />
          {:else if current === "accounts"}
            <Accounts {view} onOpen={openAccount} />
          {:else if current === "usage"}
            <Usage />
          {:else if current === "profiles"}
            <Profiles />
          {:else if current === "team"}
            <Team />
          {:else if current === "machines"}
            <Machines />
          {:else}
            <Privacy />
          {/if}
        </div>
        {/key}
      </main>
    </div>
  </div>

  <Sheet.Root bind:open={drawer}>
    <Sheet.Content side="left" class="bg-rail w-[280px] p-0">
      <Sheet.Title class="sr-only">Navigation</Sheet.Title>
      <Sidebar {current} {view} {isMac} onSearch={() => { drawer = false; searching = true; }} onOpenAccount={openAccount} onNavigate={() => (drawer = false)} />
    </Sheet.Content>
  </Sheet.Root>

  <AccountSheet account={opened} isLast={opened !== null && opened.id === view?.lastUsed?.id} onClose={() => (openId = null)} />
  <CommandMenu bind:open={searching} sections={SECTIONS} {view} onOpenAccount={openAccount} />
{/if}
