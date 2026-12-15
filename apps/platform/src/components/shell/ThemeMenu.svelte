<script lang="ts">
  // The appearance switch: an icon showing the current mode, opening System / Light / Dark.
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import Sun from "@lucide/svelte/icons/sun";
  import Moon from "@lucide/svelte/icons/moon";
  import Monitor from "@lucide/svelte/icons/monitor";
  import { theme, type ThemeMode } from "../../lib/theme.svelte";

  const MODES = [
    { id: "system", label: "System", icon: Monitor },
    { id: "light", label: "Light", icon: Sun },
    { id: "dark", label: "Dark", icon: Moon },
  ] as const;
  const current = $derived(MODES.find((m) => m.id === theme.mode) ?? MODES[0]);
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      <button
        {...props}
        class="text-ink-2 hover:text-ink hover:bg-panel grid size-9 place-items-center rounded-lg transition-colors"
        aria-label="Appearance: {current.label}"
        title="Appearance"
      >
        <current.icon class="size-[18px]" aria-hidden="true" />
      </button>
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Content align="end" class="min-w-36">
    <DropdownMenu.RadioGroup value={theme.mode} onValueChange={(v) => theme.set(v as ThemeMode)}>
      {#each MODES as m (m.id)}
        <DropdownMenu.RadioItem value={m.id}>
          <m.icon class="text-ink-3 size-4" aria-hidden="true" />
          {m.label}
        </DropdownMenu.RadioItem>
      {/each}
    </DropdownMenu.RadioGroup>
  </DropdownMenu.Content>
</DropdownMenu.Root>
