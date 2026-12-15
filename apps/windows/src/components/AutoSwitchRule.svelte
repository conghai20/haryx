<script lang="ts">
  // The auto-switch rule (DESIGN.md "Auto-switch rule"): one block every provider uses, in the same
  // words and controls as macOS's AutoSwitchRule. An "Auto-switch" switch, "Switch away at" with a
  // stepper and "%", a Tide Staff preview with the line where it switches, the provider's other
  // rows, and the less-used options behind "Advanced" (closed by default, remembered per provider).
  import type { Snippet } from "svelte";
  import { feed } from "../lib/feed.svelte";
  import { tightestWindow } from "../lib/feed";
  import { rangeText, type ThresholdRule } from "../lib/threshold";
  import Disclosure from "./Disclosure.svelte";
  import SettingSwitch from "./SettingSwitch.svelte";
  import Setting from "./Setting.svelte";
  import ThresholdPreview from "./ThresholdPreview.svelte";
  import ThresholdStepper from "./ThresholdStepper.svelte";

  let {
    provider,
    on,
    caption,
    disabled = false,
    ontoggle,
    threshold = undefined,
    rule = undefined,
    onthreshold = undefined,
    footer,
    windowCaption = "its 5-hour or weekly window",
    status = undefined,
    extra = undefined,
    advanced = undefined,
  }: {
    provider: string;
    on: boolean;
    caption: string;
    disabled?: boolean;
    ontoggle: (on: boolean) => void;
    /** The threshold, with its rule and setter; leave out where the provider has none (Antigravity). */
    threshold?: number | null;
    rule?: ThresholdRule;
    onthreshold?: (pct: number) => void;
    footer: string;
    /** What the line is a share of, in the threshold's caption. */
    windowCaption?: string;
    status?: Snippet;
    extra?: Snippet;
    advanced?: Snippet;
  } = $props();

  let inUse = $derived(feed.inUse(provider));
  let reading = $derived(inUse?.windows.find((w) => w.kind === "fiveHour")?.pct ?? tightestWindow(inUse?.windows ?? [])?.pct ?? null);
</script>

<div class="rule">
  <SettingSwitch label="Auto-switch" {caption} checked={on} {disabled} onchange={ontoggle} />
  {#if status}{@render status()}{/if}
  {#if rule && onthreshold && threshold !== undefined}
    <Setting
      label="Switch away at"
      caption="When the account in use reaches this much of {windowCaption}. {rangeText(rule)}."
      for="{provider}-threshold"
    >
      <ThresholdStepper id="{provider}-threshold" value={threshold} {rule} label="Switch away at" {disabled} onchange={onthreshold} />
    </Setting>
    {#if threshold != null}
      <ThresholdPreview pct={reading} account={inUse?.label ?? null} line={threshold} verb="switches" />
    {/if}
  {/if}
  {#if extra}{@render extra()}{/if}
  {#if advanced}
    <Disclosure storageKey="haryx.autoAdvanced.{provider}">{@render advanced()}</Disclosure>
  {/if}
  <p class="settings-note">{footer}</p>
</div>

<style>
  /* The settings column width, also where the pane itself runs full width (the log beside Claude's). */
  .rule {
    max-width: 640px;
  }
</style>
