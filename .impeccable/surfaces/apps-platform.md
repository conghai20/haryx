---
version: 1
slug: "apps-platform"
primary_target: "apps/platform"
related_targets: []
---

# HaryX web (apps/platform)

Scope: the signed-in web at haryx.wecoap.com/platform/ plus its way in (WeCoAp sign-in, sync passphrase unlock). Mode: Operate.

Audience and job: developers with several Claude accounts, plus first-timers. Main visit: account overview (who was used last, how full each account is, which machines). Also usage history, profiles, machines, privacy (consents, export, erase). Desktop and phone equally.

Constraints: same HaryX world as site/ (Soft White / Midnight Navy grounds, Geist, Space Grotesk figures, Geist Mono commands, X mark, tide line). Owner steer 2026-12-15: rounded corners, very soft (panels 12px, controls 8px, tags 4px; owner asked for less soft, a little square), kept minimal; sidebar shell. Components from shadcn-svelte (owner request), themed to that world. CSP is style-src 'self' and script-src 'self'. Web data is synced readings, never live: no "in use now", no rotation verdict, no pace or reset (sync carries none); every figure says when and from which machine it was read. Steer from owner: high-end minimal SaaS, creative, inheriting haryx.wecoap.com and wecoap.com.

## Direction contract

THESIS: A quiet console that opens on the week: the account used last and a seven-day tide of every account share the first band, so "who is filling up" reads before any table. Refuses the grey admin sidebar of boxed stat tiles and the edge-to-edge data grid.

OWN-WORLD: Soft White ground #f1f5f9, sidebar a half-step deeper (#e8edf3), content on raised white (#fff) panels at 12px radius with a 1px hairline and no shadow beyond a 1px lift; controls 8px, tags 4px. Navy ink; cyan only for last-used and the selected line; amber from 85%, red at 100%. Space Grotesk for figures and the wordmark, Geist for everything else. Tide Staffs as rounded 6px tracks. Midnight Navy in dark.

STORY: The visitor sees which account they used last and how full it is, sees which accounts climbed this week, and opens one account, the month's usage, a machine or the team from the sidebar or ⌘K.

FIRST VIEWPORT: 248px sidebar (wordmark, Jump to ⌘K, Overview / Accounts / Usage / Profiles / Team / Machines / Privacy, compact last-used block and user at the foot). Content top band: hero panel left (name in 48px display, org, 5-hour and week figures with staffs, read when and where), week tide panel right (one line per account, last-used in cyan). Below, the accounts table panel; the primary action is opening an account row.

FORM: Week tide, position 6 on my ordered list (dealt 4, 6, 5; owner picked the third card), seed: 9f91a60e5d90c0aa. Signature move: the week tide chart, whose last-used line continues as the cyan tide line under the hero.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
