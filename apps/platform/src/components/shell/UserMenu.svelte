<script lang="ts">
  // The signed-in person, at the foot of the sidebar: their WeCoAp email and the account actions.
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import ChevronsUpDown from "@lucide/svelte/icons/chevrons-up-down";
  import { auth } from "../../lib/auth.svelte";
  import { accountConsoleUrl } from "../../lib/config";
  import { syncLock } from "../../lib/synclock";

  const initial = $derived((auth.email ?? "?").slice(0, 1).toUpperCase());
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      <button
        {...props}
        class="hover:bg-panel focus-visible:bg-panel flex h-12 w-full min-w-0 items-center gap-3 rounded-xl px-2.5 text-left text-sm transition-colors outline-none"
        aria-label="Account menu for {auth.email ?? 'you'}"
      >
        <span class="bg-ink text-background grid size-7 shrink-0 place-items-center rounded-full text-xs font-semibold" aria-hidden="true">{initial}</span>
        <span class="min-w-0 flex-1">
          <span class="text-ink block truncate font-medium">{auth.email ?? "Signed in"}</span>
          <span class="text-ink-3 block truncate text-xs">WeCoAp account</span>
        </span>
        <ChevronsUpDown class="text-ink-3 size-4 shrink-0" aria-hidden="true" />
      </button>
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Content side="top" align="start" class="w-(--bits-dropdown-menu-anchor-width) min-w-60">
    <DropdownMenu.Label class="text-ink-3 truncate font-normal">{auth.email ?? "Signed in with WeCoAp"}</DropdownMenu.Label>
    <DropdownMenu.Separator />
    {#if syncLock.status === "unlocked"}
      <DropdownMenu.Item onSelect={() => syncLock.lock()}>Lock synced data</DropdownMenu.Item>
    {/if}
    <DropdownMenu.Item onSelect={() => window.open(accountConsoleUrl(), "_blank", "noopener")}>WeCoAp account</DropdownMenu.Item>
    <DropdownMenu.Item onSelect={() => (location.hash = "#privacy")}>Privacy center</DropdownMenu.Item>
    <DropdownMenu.Separator />
    <DropdownMenu.Item onSelect={() => auth.signOut()}>Sign out of HaryX web</DropdownMenu.Item>
  </DropdownMenu.Content>
</DropdownMenu.Root>
