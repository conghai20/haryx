<script lang="ts">
  // Species and colour for any provider's account mascot, as in Claude's details panel (Advanced).
  // `style` is what is shown now; `onsave` stores a choice, null going back to the hashed default.
  import { SPECIES, baseHue, speciesTitle, type Style } from "../lib/mascot";
  import type { MascotStyle } from "../lib/types";

  let { style, onsave }: { style: Style; onsave: (s: MascotStyle | null) => Promise<void> } = $props();

  /** The colour slider's value while it is dragged, before it is saved. */
  let draggedHue = $state<number | null>(null);
  let hue = $derived(draggedHue ?? style.hue ?? baseHue(style.species));

  async function saveHue() {
    if (draggedHue == null) return;
    await onsave({ species: style.species, hue: draggedHue });
    draggedHue = null;
  }
</script>

<div class="field">
  <label for="mascot-species">Mascot</label>
  <select id="mascot-species" value={style.species} onchange={(e) => onsave({ species: e.currentTarget.value, hue: style.hue })}>
    {#each SPECIES as id (id)}<option value={id}>{speciesTitle(id)}</option>{/each}
  </select>
</div>
<div class="field">
  <label for="mascot-hue">Mascot colour</label>
  <div class="range">
    <input
      id="mascot-hue"
      type="range"
      min="0"
      max="1"
      step="0.01"
      value={hue}
      aria-valuetext={style.hue == null && draggedHue == null ? "default" : `hue ${Math.round(hue * 360)} degrees`}
      style:accent-color="hsl({hue * 360} 76% 58%)"
      oninput={(e) => (draggedHue = Number(e.currentTarget.value))}
      onchange={saveHue}
    />
    <button class="mini" onclick={() => onsave(null)}>Reset</button>
  </div>
</div>

<style>
  .field {
    display: grid;
    grid-template-columns: minmax(96px, auto) 1fr;
    align-items: center;
    gap: 8px;
  }
  .field label {
    color: var(--label-2);
  }
  .range {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .range input[type="range"] {
    flex: 1;
    min-width: 0;
  }
</style>
