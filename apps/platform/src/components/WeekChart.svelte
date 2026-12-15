<script lang="ts">
  // The Overview's signature: the last seven days of every account's weekly reading on one chart.
  // It answers "who is filling up": the account used last (cyan) and every account at 85% or more
  // (amber, red) are drawn strong, each hot one with its own dash, and named at the line's end;
  // the rest fade to a quiet band. Hovering or focusing an account in the list brings its line up.
  // No pace claim: sync carries no week start or reset. Drawn at its rendered size so strokes
  // never scale.
  import { clock } from "../lib/clock.svelte";
  import { WEEK_S, fillOf, type Overview } from "../lib/overview";
  import { drawPath, popIn } from "../lib/motion";

  let { view, onOpen }: { view: Overview; onOpen: (id: string) => void } = $props();

  const H = 220;
  const PAD = { top: 12, right: 96, bottom: 26, left: 36 };
  const DASHES = [undefined, "7 4", "2 4", "10 4 2 4"];
  let width = $state(0);
  let focus = $state<string | null>(null);

  const now = $derived(clock.now);
  const plotW = $derived(Math.max(width - PAD.left - PAD.right, 1));
  const plotH = H - PAD.top - PAD.bottom;
  const x = (at: number) => PAD.left + ((at - (now - WEEK_S)) / WEEK_S) * plotW;
  const y = (pct: number) => PAD.top + plotH - (Math.min(Math.max(pct, 0), 100) / 100) * plotH;

  // Accounts with a curve to draw, the last-used one last so it sits on top.
  const lines = $derived(
    view.accounts
      .filter((a) => a.week.length >= 2)
      .map((a) => {
        const lastPct = a.week[a.week.length - 1]!.pct;
        return {
          id: a.id,
          title: a.title,
          pct: lastPct,
          isLast: view.lastUsed?.id === a.id,
          fill: fillOf(lastPct),
          d: `M${a.week.map((p) => `${x(p.at).toFixed(1)} ${y(p.pct).toFixed(1)}`).join(" L")}`,
          end: { x: x(a.week[a.week.length - 1]!.at), y: y(lastPct) },
        };
      })
      .sort((a, b) => Number(a.isLast) - Number(b.isLast) || a.pct - b.pct),
  );
  const ranked = $derived([...lines].sort((a, b) => b.pct - a.pct));
  const strong = (l: { isLast: boolean; fill: string }) => l.isLast || l.fill !== "normal";
  // Each hot account (85%+, not the cyan one) gets its own dash, highest first, so two amber lines
  // never read as one.
  const dashOf = $derived(
    new Map(ranked.filter((l) => l.fill !== "normal" && !l.isLast).map((l, i) => [l.id, DASHES[i % DASHES.length]])),
  );
  const short = (title: string) => (title.includes("@") ? title.split("@")[0]! : title);
  // End labels for the strong lines, nudged apart so none overlap.
  const labels = $derived.by(() => {
    const out = lines.filter(strong).map((l) => ({ id: l.id, text: `${short(l.title)} ${Math.round(l.pct)}%`, x: l.end.x + 8, y: l.end.y, fill: l.fill, isLast: l.isLast }));
    out.sort((a, b) => a.y - b.y);
    for (let i = 1; i < out.length; i++) out[i]!.y = Math.max(out[i]!.y, out[i - 1]!.y + 14);
    return out;
  });

  const days = $derived(
    Array.from({ length: 7 }, (_, i) => {
      const at = now - WEEK_S + (i + 0.5) * 86_400;
      return { at, label: new Date(at * 1000).toLocaleDateString(undefined, { weekday: "short" }) };
    }),
  );

  const stroke = (l: (typeof lines)[number]) =>
    l.fill === "red" ? "stroke-red" : l.fill === "amber" ? "stroke-amber" : l.isLast ? "stroke-live" : "stroke-ink-3";
  const dim = (l: (typeof lines)[number]) => (focus === null ? (strong(l) ? 1 : 0.28) : focus === l.id ? 1 : 0.12);
  const textTone = (fill: string, isLast: boolean) =>
    fill === "red" ? "fill-red-text" : fill === "amber" ? "fill-amber-text" : isLast ? "fill-live-text" : "fill-ink-2";
  const tone = (fill: string) => (fill === "red" ? "text-red-text" : fill === "amber" ? "text-amber-text" : "text-ink");
  const summary = $derived(
    lines.length
      ? `Weekly use over the last seven days. Highest now: ${ranked.slice(0, 3).map((l) => `${l.title} ${Math.round(l.pct)}%`).join(", ")}.`
      : "Not enough weekly readings yet to draw the week.",
  );
</script>

<section class="panel flex min-w-0 flex-col p-6 sm:p-8" aria-labelledby="week-heading">
  <div class="flex items-baseline justify-between gap-4">
    <h2 id="week-heading" class="text-[15px] font-semibold">This week</h2>
    <span class="text-ink-3 text-xs">Weekly window, past 7 days · amber at 85%</span>
  </div>

  {#if lines.length === 0}
    <p class="text-ink-3 grid flex-1 place-items-center py-16 text-sm">Not enough weekly readings yet. The week draws once a machine has synced two.</p>
  {:else}
    <div class="mt-5 grid min-w-0 flex-1 gap-6 xl:grid-cols-[minmax(0,1fr)_13.5rem]">
      <div class="min-w-0" bind:clientWidth={width}>
        <svg class="block w-full overflow-visible" height={H} viewBox="0 0 {Math.max(width, 1)} {H}" role="img" aria-label={summary}>
          {#each [0, 50, 100] as g (g)}
            <line x1={PAD.left} x2={PAD.left + plotW} y1={y(g)} y2={y(g)} class="stroke-rule" stroke-width="1" stroke-dasharray={g === 0 ? undefined : "2 4"} />
            <text x={PAD.left - 10} y={y(g)} dy="0.32em" text-anchor="end" class="fill-ink-3 text-[11px] tabular-nums">{g}%</text>
          {/each}
          <line x1={PAD.left} x2={PAD.left + plotW} y1={y(85)} y2={y(85)} class="stroke-amber" stroke-opacity="0.55" stroke-width="1" stroke-dasharray="2 4" />
          {#each days as d (d.at)}
            <text x={x(d.at)} y={H - 6} text-anchor="middle" class="fill-ink-3 text-[11px]">{d.label}</text>
          {/each}
          {#each lines as l (l.id)}
            <g style:opacity={dim(l)} class="transition-opacity duration-200">
              <path use:drawPath={0.15} d={l.d} fill="none" class={stroke(l)} stroke-width={strong(l) || focus === l.id ? 2.25 : 1.25} stroke-dasharray={dashOf.get(l.id)} stroke-linejoin="round" stroke-linecap="round" />
              {#if strong(l) || focus === l.id}
                <circle use:popIn={strong(l) ? 1.15 : 0} cx={l.end.x} cy={l.end.y} r="4" class="{l.fill === 'red' ? 'fill-red' : l.fill === 'amber' ? 'fill-amber' : l.isLast ? 'fill-live' : 'fill-ink-3'} stroke-panel" stroke-width="2" />
              {/if}
            </g>
          {/each}
          {#each labels as lb (lb.id)}
            <text use:popIn={1.2} x={lb.x} y={lb.y} dy="0.32em" class="text-[11.5px] font-medium tabular-nums {textTone(lb.fill, lb.isLast)}" style:opacity={focus === null || focus === lb.id ? 1 : 0.2}>{lb.text}</text>
          {/each}
        </svg>
      </div>

      <ol class="grid max-h-[15.5rem] content-start gap-0.5 overflow-y-auto pr-1 pb-6 [mask-image:linear-gradient(to_bottom,black_80%,transparent)]" aria-label="Accounts by weekly use">
        {#each ranked as l (l.id)}
          <li>
            <button
              class="hover:bg-secondary focus-visible:bg-secondary flex h-9 w-full min-w-0 items-center gap-2.5 rounded-lg px-2 text-left text-[13px] transition-colors"
              onmouseenter={() => (focus = l.id)}
              onmouseleave={() => (focus = null)}
              onfocus={() => (focus = l.id)}
              onblur={() => (focus = null)}
              onclick={() => onOpen(l.id)}
            >
              <svg class="w-4 shrink-0 overflow-visible" height="2" aria-hidden="true"><line x1="0" x2="16" y1="1" y2="1" class={stroke(l)} stroke-width="2" stroke-dasharray={dashOf.get(l.id)} stroke-opacity={strong(l) ? 1 : 0.5} /></svg>
              <span class="min-w-0 flex-1 truncate {l.isLast ? 'font-semibold' : ''}">{l.title}</span>
              <span class="tabular-nums font-medium {tone(l.fill)}">{Math.round(l.pct)}%</span>
            </button>
          </li>
        {/each}
      </ol>
    </div>
  {/if}
</section>
