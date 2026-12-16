<script lang="ts">
  // The console's navigation: wordmark, Jump to (⌘K), the sections, then the account used last and
  // the signed-in person at the foot. Fixed on desktop; on phones the same content opens as a drawer.
  import SearchIcon from "@lucide/svelte/icons/search";
  import LayoutDashboard from "@lucide/svelte/icons/layout-dashboard";
  import UsersIcon from "@lucide/svelte/icons/users";
  import ChartColumn from "@lucide/svelte/icons/chart-column";
  import Layers from "@lucide/svelte/icons/layers";
  import UsersRound from "@lucide/svelte/icons/users-round";
  import Laptop from "@lucide/svelte/icons/laptop";
  import Shield from "@lucide/svelte/icons/shield";
  import LockIcon from "@lucide/svelte/icons/lock";
  import Wordmark from "../brand/Wordmark.svelte";
  import Mark from "../brand/Mark.svelte";
  import ThemeMenu from "./ThemeMenu.svelte";
  import SidebarLast from "./SidebarLast.svelte";
  import UserMenu from "./UserMenu.svelte";
  import { SECTIONS, type SectionId } from "../../lib/sections";
  import type { Overview } from "../../lib/overview";
  import { vault } from "../../lib/vault.svelte";

  let {
    current,
    view,
    isMac,
    onSearch,
    onOpenAccount,
    onNavigate,
  }: {
    current: SectionId;
    view: Overview | null;
    isMac: boolean;
    onSearch: () => void;
    onOpenAccount: (id: string) => void;
    onNavigate?: () => void;
  } = $props();

  const ICONS = { overview: LayoutDashboard, accounts: UsersIcon, usage: ChartColumn, profiles: Layers, team: UsersRound, machines: Laptop, privacy: Shield } as const;
  const locked = $derived(vault.state !== "ready");
  const count = (id: SectionId): number | null => (id === "accounts" && view ? view.accounts.length : id === "machines" && vault.machines.length ? vault.machines.length : null);
</script>

<div class="flex h-full flex-col gap-5 px-3 pt-5 pb-3">
  <div class="flex items-center justify-between gap-2">
  <a href="https://haryx.wecoap.com" class="text-ink mx-2 flex w-fit items-center gap-2.5 no-underline" aria-label="HaryX home page">
    <span class="bg-panel border-panel-edge grid size-9 place-items-center rounded-lg border shadow-(--panel-lift)"><Mark class="h-6 w-auto" /></span>
    <Wordmark class="text-[16px]" />
  </a>
  <ThemeMenu />
  </div>

  <button
    class="bg-panel border-panel-edge text-ink-3 hover:text-ink hover:border-rule-strong flex h-10 items-center gap-2.5 rounded-xl border px-3 text-sm shadow-(--panel-lift) transition-colors"
    onclick={onSearch}
    aria-keyshortcuts={isMac ? "Meta+K" : "Control+K"}
  >
    <SearchIcon class="size-4" aria-hidden="true" />
    <span class="flex-1 text-left">Jump to</span>
    <kbd class="bg-secondary rounded-md px-1.5 py-0.5 font-sans text-[11px] font-medium">{isMac ? "⌘" : "Ctrl"} K</kbd>
  </button>

  <nav aria-label="Sections">
    <ul class="grid gap-0.5">
      {#each SECTIONS as s (s.id)}
        {@const Icon = ICONS[s.id]}
        {@const n = count(s.id)}
        {@const on = s.id === current}
        <li>
          <a
            href="#{s.id}"
            onclick={onNavigate}
            aria-current={on ? "page" : undefined}
            class="relative flex h-10 items-center gap-3 rounded-xl px-2.5 text-[14px] no-underline transition-colors {on ? 'text-ink font-semibold' : 'text-ink-2 hover:text-ink hover:bg-panel/60 font-medium'}"
          >
            <Icon class="size-[18px] shrink-0 {on ? 'text-live' : 'text-ink-3'}" aria-hidden="true" />
            <span class="relative flex-1">
              {s.label}
              {#if on}
                <!-- The active section is marked by a short stretch of the tide line. -->
                <svg class="text-live absolute -bottom-2 left-0 h-[6px] w-7 overflow-visible" viewBox="0 0 28 6" aria-hidden="true"><path d="M0 4 C 5 4, 7 1, 12 1 S 19 5, 28 2" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" /></svg>
              {/if}
            </span>
            {#if s.needsUnlock && locked && vault.state !== "loading" && vault.state !== "syncOff" && vault.state !== "error"}
              <LockIcon class="text-ink-3 size-3.5" aria-label="Locked" />
            {:else if n !== null}
              <span class="text-ink-3 text-xs tabular-nums">{n}</span>
            {/if}
          </a>
        </li>
      {/each}
    </ul>
  </nav>

  <div class="mt-auto grid gap-2">
    {#if view?.lastUsed?.reading && current !== "overview"}
      <SidebarLast last={view.lastUsed} onOpen={onOpenAccount} />
    {/if}
    <UserMenu />
  </div>
</div>
