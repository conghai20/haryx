<script lang="ts">
  // An account's pixel mascot (macOS MascotView): its species and colour, its mood's pose and mark,
  // animated at the mood's frame rate with a per-account phase. Still under reduced motion, and
  // paused while the window is hidden.
  import { store } from "../lib/store.svelte";
  import {
    CANVAS,
    fps,
    identityKey,
    phase,
    pixels,
    poseAt,
    speciesTitle,
    stillPose,
    type Mood,
    type Style,
  } from "../lib/mascot";
  import type { Account } from "../lib/types";
  import { badgeDiameter, logoOf } from "../lib/feed";
  import Icon from "./Icon.svelte";

  // `style` previews a choice before it is saved (the inspector's colour slider). Another provider's
  // account has no Claude `account`: it passes a `seed` (its hashed species), a `mood` and its
  // `provider`, whose logo sits at the bottom-right (Claude's too: DESIGN.md Provider Badge).
  let {
    account,
    size,
    style,
    seed,
    mood: given,
    provider,
  }: { account?: Account; size: number; style?: Style; seed?: string; mood?: Mood; provider?: string } = $props();

  let badge = $derived(provider ?? (account ? "claude" : null));
  let diameter = $derived(badgeDiameter(size));

  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  let reduced = $state(motion.matches);
  let seconds = $state(Date.now() / 1000);
  let canvas = $state<HTMLCanvasElement>();

  let key = $derived(account ? identityKey(account) : (seed ?? ""));
  let shown = $derived(style ?? (account ? store.styleFor(account) : store.styleByKey(key)));
  let mood = $derived(given ?? (account ? store.moodFor(account) : "idle"));
  let pose = $derived(reduced ? stillPose(mood) : poseAt(seconds, mood, phase(key)));
  let grid = $derived(pixels(shown, pose));

  $effect(() => {
    const onChange = () => (reduced = motion.matches);
    motion.addEventListener("change", onChange);
    return () => motion.removeEventListener("change", onChange);
  });

  $effect(() => {
    if (reduced) return;
    const timer = setInterval(() => {
      if (!document.hidden) seconds = Date.now() / 1000;
    }, 1000 / fps(mood));
    return () => clearInterval(timer);
  });

  $effect(() => {
    const ctx = canvas?.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, CANVAS, CANVAS);
    grid.forEach((row, y) =>
      row.forEach((color, x) => {
        if (!color) return;
        ctx.fillStyle = color;
        ctx.fillRect(x, y, 1, 1);
      }),
    );
  });
</script>

<span class="mascot" role="img" aria-label="{speciesTitle(shown.species)} mascot, {mood}">
  <canvas bind:this={canvas} width={CANVAS} height={CANVAS} style:width="{size}px" style:height="{size}px"></canvas>
  {#if badge}
    <span class="logo" style:width="{diameter}px" style:height="{diameter}px">
      <Icon name={logoOf(badge)} size={Math.round(diameter * 0.7)} />
    </span>
  {/if}
</span>

<style>
  .mascot {
    position: relative;
    display: block;
    flex-shrink: 0;
  }
  /* Cut out of the mascot: the window's background, ringed in the colour of the surface beneath
     (a card sets --badge-ring). Identity, not state: never cyan, amber or red. */
  .logo {
    position: absolute;
    right: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--bg);
    outline: 1.5px solid var(--badge-ring, var(--bg));
    color: var(--label-2);
  }
  canvas {
    display: block;
    image-rendering: pixelated;
  }
</style>
