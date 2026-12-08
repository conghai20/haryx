<script lang="ts">
  // A Tide Staff from 0 to 100% with the account in use's reading as its fill and a 1px line, with
  // "switches here" (or "skips here"), at the threshold. The words under it say the same in text.
  import { figure, previewCaption, previewTier } from "../lib/threshold";

  let {
    pct,
    account = null,
    line,
    verb,
    indent = false,
  }: { pct: number | null; account?: string | null; line: number; verb: string; indent?: boolean } = $props();

  let at = $derived(Math.max(0, Math.min(100, line)));
  let fill = $derived(pct == null ? null : previewTier(pct, line));
  // The words sit left of the line once it is past the middle, so they never run off the end.
  let flip = $derived(at > 60);
</script>

<div class="preview" class:indent role="img" aria-label={previewCaption(pct, account, line, verb)}>
  <div class="mark" style:left="{at}%" class:flip>{verb} here</div>
  <div class="staff">
    {#if pct != null}<div class="fill {fill}" style:width="{Math.max(0, Math.min(100, pct))}%"></div>{/if}
    <div class="line" style:left="{at}%"></div>
  </div>
  <div class="caption secondary">{previewCaption(pct, account, line, verb)}</div>
  <span class="visually-hidden">{figure(line)}%</span>
</div>

<style>
  .preview {
    position: relative;
    padding: 4px 0 10px;
  }
  .preview.indent {
    padding-left: 18px;
  }
  .mark {
    position: relative;
    width: max-content;
    font-size: 11px;
    color: var(--label);
    transform: translateX(4px);
    margin-bottom: 3px;
  }
  .mark.flip {
    transform: translateX(calc(-100% - 4px));
  }
  .staff {
    position: relative;
    height: 6px;
    margin-bottom: 6px;
    background: var(--track);
    border-radius: var(--radius-staff);
  }
  .fill {
    height: 100%;
    border-radius: var(--radius-staff);
  }
  .fill.live {
    background: var(--cyan);
  }
  .fill.warn {
    background: var(--amber);
  }
  .fill.limit {
    background: var(--red);
  }
  .line {
    position: absolute;
    top: -3px;
    bottom: -3px;
    width: 1px;
    margin-left: -0.5px;
    background: var(--label);
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  @media (forced-colors: active) {
    .staff,
    .fill,
    .line {
      forced-color-adjust: none;
    }
    .staff {
      background: Canvas;
      border: 1px solid CanvasText;
    }
    .fill.live,
    .fill.warn,
    .fill.limit {
      background: Highlight;
    }
    .line {
      background: CanvasText;
    }
  }
</style>
