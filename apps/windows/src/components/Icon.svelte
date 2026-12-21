<script lang="ts" module>
  // HaryX's icon set for Windows: one 16px grid, 1.5 stroke, round joins, drawn in currentColor so an
  // icon takes its control's colour. Stands in for the SF Symbols the macOS app uses, one for one.
  const PATHS = {
    accounts:
      "M5.5 7.25a2.25 2.25 0 1 0 0-4.5 2.25 2.25 0 0 0 0 4.5ZM1.75 13.25c0-2.07 1.68-3.5 3.75-3.5s3.75 1.43 3.75 3.5M10.75 7.25a2 2 0 1 0 0-4M11.75 9.9c1.45.35 2.5 1.6 2.5 3.35",
    usage: "M2.25 13.75h11.5M4 11.25v-3.5M7 11.25v-8M10 11.25v-5.5M13 11.25v-2",
    sessions: "M1.75 8h2.5l1.75-4 3 8 1.75-4h3.5",
    autoSwitch:
      "M12.75 6.25A5 5 0 0 0 3.6 5M3.25 2.75V5.1h2.35M3.25 9.75A5 5 0 0 0 12.4 11M12.75 13.25V10.9H10.4",
    wake: "M8 14.25a5 5 0 1 0 0-10 5 5 0 0 0 0 10ZM8 6.5v2.75l1.75 1.25M2.5 3.75 4.25 2.25M13.5 3.75l-1.75-1.5",
    // CI secrets (macOS SF Symbol `key`): a ring and a bit.
    ci: "M5.25 10.75a2.75 2.75 0 1 0 0-5.5 2.75 2.75 0 0 0 0 5.5ZM8 8h6.25M11.5 8v2.25M13.5 8v1.5",
    mappings:
      "M1.75 4.25c0-.55.45-1 1-1h3.1l1.4 1.5h5.99c.55 0 1 .45 1 1v6.5c0 .55-.45 1-1 1H2.75c-.55 0-1-.45-1-1zM8 10.75h3.25M9.75 9.25l1.5 1.5-1.5 1.5",
    profiles: "M8 1.75 13.75 4.75v6.5L8 14.25 2.25 11.25v-6.5zM2.25 4.75 8 7.75l5.75-3M8 7.75v6.5",
    settings:
      "M2.25 4.25h6.5M11.75 4.25h2M2.25 8h2M7.25 8h6.5M2.25 11.75h5.5M10.75 11.75h3M10.25 2.75v3M5.75 6.5v3M9.25 10.25v3",
    // Second brain (macOS SF Symbol `brain`): two lobes either side of a centre line.
    brain:
      "M8 2.75v10.5M8 2.75a2.25 2.25 0 0 0-4 1.25 2.25 2.25 0 0 0-1.5 3.6 2.4 2.4 0 0 0 1.5 4.15A2.25 2.25 0 0 0 8 13.25M8 2.75a2.25 2.25 0 0 1 4 1.25 2.25 2.25 0 0 1 1.5 3.6 2.4 2.4 0 0 1-1.5 4.15A2.25 2.25 0 0 1 8 13.25M5.25 7.25h1.25M9.5 9h1.25",
    backup:
      "M2.25 9.25h11.5v3.5c0 .55-.45 1-1 1h-9.5c-.55 0-1-.45-1-1zM2.25 9.25l1.6-5.1c.13-.42.52-.65.95-.65h6.4c.43 0 .82.23.95.65l1.6 5.1M11.25 11.5h.01",
    preferences:
      "M8 10.25a2.25 2.25 0 1 0 0-4.5 2.25 2.25 0 0 0 0 4.5ZM6.9 1.75h2.2l.35 1.65 1.2.7 1.6-.53 1.1 1.9-1.25 1.13v1.4l1.25 1.13-1.1 1.9-1.6-.53-1.2.7-.35 1.65H6.9l-.35-1.65-1.2-.7-1.6.53-1.1-1.9L3.9 8.7V7.3L2.65 6.17l1.1-1.9 1.6.53 1.2-.7z",
    about: "M8 14.25a6.25 6.25 0 1 0 0-12.5 6.25 6.25 0 0 0 0 12.5ZM8 7.25v4M8 4.75h.01",
    account: "M8 14.25a6.25 6.25 0 1 0 0-12.5 6.25 6.25 0 0 0 0 12.5ZM8 8.25a2 2 0 1 0 0-4 2 2 0 0 0 0 4ZM4.1 12.5c.75-1.4 2.2-2.25 3.9-2.25s3.15.85 3.9 2.25",
    team: "M6 7.75a2.25 2.25 0 1 0 0-4.5 2.25 2.25 0 0 0 0 4.5ZM1.75 13.25c.5-2 2.2-3.25 4.25-3.25s3.75 1.25 4.25 3.25M11 7.25a1.75 1.75 0 1 0 0-3.5M12.25 10.25c1 .5 1.75 1.5 2 3",
    refresh: "M13.25 8A5.25 5.25 0 1 1 11.6 4.2M13.25 2.25v2.5h-2.5",
    terminal: "M2.25 3.25h11.5v9.5H2.25zM4.75 6.25l2 1.75-2 1.75M8.5 10h2.75",
    dashboard: "M2.25 11.75a5.75 5.75 0 1 1 11.5 0M8 11.75l2.75-3.5M4.25 9.5h.01M8 6h.01M11.75 9.5h.01",
    undo: "M5.25 2.75 2.25 5.75l3 3M2.25 5.75h7a4.5 4.5 0 0 1 0 9H6",
    close: "M4 4l8 8M12 4l-8 8",
    more: "M3.5 8h.01M8 8h.01M12.5 8h.01",
    plus: "M8 3v10M3 8h10",
    switch: "M2.75 5.25h10.5M10.25 2.25l3 3-3 3M13.25 10.75H2.75M5.75 7.75l-3 3 3 3",
    chevronRight: "M6 3.5 10.5 8 6 12.5",
    chevronUp: "M3.5 10 8 5.5 12.5 10",
    external: "M9.25 2.75h4v4M13.25 2.75 7.5 8.5M11.75 9.5v3.25c0 .55-.45 1-1 1h-7.5c-.55 0-1-.45-1-1v-7.5c0-.55.45-1 1-1H6.5",
    check: "M3.25 8.25 6.5 11.5l6.25-7",
    // The agent inventory's cells: does not have it, a different copy, turned off.
    minus: "M4.75 8h6.5",
    differs: "M3.5 6.25h9M3.5 9.75h9M10.25 3.25l-4.5 9.5",
    power: "M8 2.25v5M4.9 4.25a4.75 4.75 0 1 0 6.2 0",
    warning: "M8 2.25 14.25 13.25H1.75zM8 6.5v3M8 11.25h.01",
    key: "M5.25 13.25a3.25 3.25 0 1 0 0-6.5 3.25 3.25 0 0 0 0 6.5ZM7.6 7.75l5.65-5.5M11 4.4l1.75 1.75M9.5 5.9l1.25 1.25",
    window: "M2.25 3.25h11.5v9.5H2.25zM2.25 5.75h11.5",
    folder: "M1.75 4.25v8h12.5v-6.5H7.5L6 4.25zM11 8v3.5M9.25 9.75h3.5",
  } as const;

  // Each provider's mark, one colour, on a 24px grid (macOS ProviderLogo draws the same paths):
  // Claude's starburst, Gemini's sparkle (filled), Antigravity's arch. Codex has a neutral prompt (a
  // chevron and a cursor in a rounded frame), not OpenAI's mark.
  const LOGOS = {
    claude: {
      d: "M12 12L12.00 2.00M12 12L15.75 5.50M12 12L20.66 7.00M12 12L19.50 12.00M12 12L20.66 17.00M12 12L15.75 18.50M12 12L12.00 22.00M12 12L8.25 18.50M12 12L3.34 17.00M12 12L4.50 12.00M12 12L3.34 7.00M12 12L8.25 5.50",
      stroke: 2.4,
    },
    gemini: { d: "M12 2C12 7.5 16.5 12 22 12C16.5 12 12 16.5 12 22C12 16.5 7.5 12 2 12C7.5 12 12 7.5 12 2Z", stroke: 0 },
    antigravity: { d: "M5 20V12A7 7 0 0 1 19 12V20", stroke: 2.4 },
    codex: { d: "M6 3H18A3 3 0 0 1 21 6V18A3 3 0 0 1 18 21H6A3 3 0 0 1 3 18V6A3 3 0 0 1 6 3ZM7.5 9L10.5 12L7.5 15M12.5 15H16.5", stroke: 2 },
    // Grok: an open eye. GitHub Copilot: a paper plane. Zed: a plain Z. Kiro: a ghost. HaryX's own neutral marks,
    // not the tools' logos.
    grok: { d: "M2 12C5 6.5 8.5 4.5 12 4.5C15.5 4.5 19 6.5 22 12C19 17.5 15.5 19.5 12 19.5C8.5 19.5 5 17.5 2 12ZM12 9A3 3 0 1 0 12 15A3 3 0 1 0 12 9Z", stroke: 2 },
    copilot: { d: "M3 11L21 3L14 21L11 13ZM11 13L21 3", stroke: 2 },
    zed: { d: "M6 5.5H18L6 18.5H18", stroke: 2.4 },
    kiro: { d: "M6 20V11A6 6 0 0 1 18 11V20L16.5 18L15 20L13.5 18L12 20L10.5 18L9 20L7.5 18L6 20ZM10 10.5V12.5M14 10.5V12.5", stroke: 2.4 },
    // A provider the app does not know yet: a plain ring.
    provider: { d: "M12 4A8 8 0 1 0 12 20A8 8 0 1 0 12 4Z", stroke: 2 },
  } as const;

  export type IconName = keyof typeof PATHS | keyof typeof LOGOS;
</script>

<script lang="ts">
  let { name, size = 16, spinning = false }: { name: IconName; size?: number; spinning?: boolean } = $props();

  // Spins while `spinning`, then finishes the current turn instead of snapping back (as macOS
  // `.spinning`): a fetch quicker than one turn still shows one whole turn.
  let turning = $state(false);
  $effect(() => {
    if (spinning) turning = true;
  });
  let logo = $derived(name in LOGOS ? LOGOS[name as keyof typeof LOGOS] : null);
</script>

<svg
  class="icon"
  class:turning
  onanimationiteration={() => {
    if (!spinning) turning = false;
  }}
  width={size}
  height={size}
  viewBox={logo ? "0 0 24 24" : "0 0 16 16"}
  fill={logo && !logo.stroke ? "currentColor" : "none"}
  stroke={logo && !logo.stroke ? "none" : "currentColor"}
  stroke-width={logo ? logo.stroke : 1.5}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  <path d={logo ? logo.d : PATHS[name as keyof typeof PATHS]} />
</svg>

<style>
  .icon {
    flex: none;
    display: block;
  }
  .turning {
    transform-origin: center;
    animation: icon-spin 0.9s linear infinite;
  }
  @keyframes icon-spin {
    to {
      transform: rotate(360deg);
    }
  }
  /* Reduce Motion swaps the spin for a gentle pulse, as macOS does. The !important outranks
     app.css's reduced-motion rule, which turns every other animation off. */
  @media (prefers-reduced-motion: reduce) {
    .turning {
      animation: icon-pulse 1.2s ease-in-out infinite !important;
    }
  }
  @keyframes icon-pulse {
    50% {
      opacity: 0.35;
    }
  }
</style>
