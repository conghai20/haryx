<script lang="ts">
  // The progress row of the install and sign-in windows: the step in words (primary text, red once
  // the run fails), over a thin staff. The staff is cyan while the run is live: a segment that moves
  // when the share done is unknown (a static, lighter full staff under reduced motion), a fill when
  // it is known. A failed run's staff is red and still; a cancelled one is an empty track.
  import type { RunProgress } from "../lib/runProgress";

  let { progress }: { progress: RunProgress } = $props();

  let indeterminate = $derived(progress.phase === "running" && progress.value == null);
  let width = $derived(
    progress.phase === "stopped" ? 0 : progress.phase === "failed" || indeterminate ? 1 : (progress.value ?? 0),
  );
</script>

<div class="progress {progress.phase}">
  <p class="label" role={progress.phase === "failed" ? "alert" : "status"}>{progress.label}</p>
  <div
    class="staff"
    role="progressbar"
    aria-label="Progress"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={indeterminate ? undefined : Math.round(width * 100)}
  >
    <span class="fill" class:indeterminate style:width={indeterminate ? undefined : `${width * 100}%`}></span>
  </div>
</div>

<style>
  .progress {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .label {
    margin: 0;
    font-size: 13px;
    color: var(--label);
    overflow-wrap: anywhere;
  }

  .failed .label {
    color: var(--red-text);
  }

  .staff {
    position: relative;
    height: 3px;
    border-radius: var(--radius-staff);
    background: var(--track);
    overflow: hidden;
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: inherit;
    background: var(--cyan);
  }

  .failed .fill {
    background: var(--red);
  }

  .fill.indeterminate {
    width: 32%;
    animation: tide 1.6s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  }

  @keyframes tide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(312.5%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .fill.indeterminate {
      width: 100%;
      opacity: 0.4;
      animation: none;
      transform: none;
    }
  }

  @media (forced-colors: active) {
    .staff {
      border: 1px solid CanvasText;
      height: 5px;
    }
    .fill {
      forced-color-adjust: none;
      background: Highlight;
    }
    .failed .fill {
      background: CanvasText;
    }
  }
</style>
