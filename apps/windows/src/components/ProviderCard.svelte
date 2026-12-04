<script lang="ts">
  // A Gemini or Antigravity account card, laid out as Claude's AccountCard: mascot, name and its
  // lines, the reading, then the card's buttons and its ⋯ menu. `wide` is the lead card above the
  // grid (Claude's In use card): larger mascot, identity left and reading right. `tag` sits by the
  // name: `live` draws it with the cyan dot (Default, Next run), else it is a quiet caption.
  import type { Snippet } from "svelte";
  import type { Mood } from "../lib/mascot";
  import Mascot from "./Mascot.svelte";
  import MenuButton, { type MenuSection } from "./MenuButton.svelte";
  import Icon from "./Icon.svelte";

  let {
    seed,
    mood,
    name,
    tag = null,
    wide = false,
    menu,
    lines,
    reading,
    actions,
  }: {
    seed: string;
    mood: Mood;
    name: Snippet;
    tag?: { text: string; live: boolean } | null;
    wide?: boolean;
    menu: MenuSection[];
    lines?: Snippet;
    reading?: Snippet;
    actions: Snippet;
  } = $props();
</script>

<article class="card" class:wide>
  <div class="more"><MenuButton sections={menu} plain ariaLabel="Account actions" title="More"><Icon name="more" size={14} /></MenuButton></div>
  <div class="identity">
    <Mascot {seed} {mood} size={wide ? 96 : 72} />
    <div class="who">
      <div class="name-row">
        {@render name()}
        {#if tag}
          <span class="tag" class:live={tag.live}>{#if tag.live}<span class="dot"></span>{/if}{tag.text}</span>
        {/if}
      </div>
      {#if lines}{@render lines()}{/if}
      {#if wide}<div class="actions">{@render actions()}</div>{/if}
    </div>
  </div>
  {#if reading}<div class="reading">{@render reading()}</div>{/if}
  {#if !wide}<div class="actions">{@render actions()}</div>{/if}
</article>

<style>
  .card {
    position: relative;
    padding: 14px;
    border-radius: var(--radius-card);
    background: var(--fill);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  /* The lead card: identity left, the reading right; stacked when too narrow for both. */
  .card.wide {
    grid-column: 1 / -1;
    flex-direction: row;
    flex-wrap: wrap;
    gap: 14px 24px;
    padding: 18px;
  }
  .wide > .identity {
    flex: 1 1 260px;
    max-width: 420px;
    min-width: 0;
  }
  .wide > .reading {
    flex: 999 1 280px;
    min-width: 0;
  }
  .identity {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }
  .who {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: 13px;
  }
  .wide .who :global(strong) {
    font-size: 16px;
  }
  .name-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px 6px;
    min-width: 0;
    padding-right: 22px;
  }
  /* The ⋯ menu in the card's corner; the name row leaves it room. */
  .more {
    position: absolute;
    top: 8px;
    right: 8px;
  }
  .tag {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--label-2);
  }
  /* The dot carries the live cyan; the words stay plain so they read at full contrast. */
  .tag.live {
    font-weight: 600;
    color: var(--label);
  }
  .tag .dot {
    width: 7px;
    height: 7px;
  }
  .actions :global(button) {
    white-space: nowrap;
  }
  .actions {
    margin-top: auto;
    padding-top: 6px;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
