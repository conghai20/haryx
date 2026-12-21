// The dashboard's sections by group, for the flyout's Dashboard chevron (macOS: hold the Dashboard
// button to pick a section). Same ids, titles and order as the sidebar in views/Dashboard.svelte.

import type { MenuSection } from "../components/MenuButton.svelte";

export const DASHBOARD_SECTIONS: readonly { group: string; items: readonly { id: string; title: string }[] }[] = [
  { group: "Monitor", items: [{ id: "accounts", title: "Accounts" }, { id: "usage", title: "Usage" }, { id: "sessions", title: "Sessions" }] },
  { group: "Automate", items: [{ id: "auto", title: "Auto-switch" }, { id: "wake", title: "Wake" }, { id: "ci", title: "CI secrets" }, { id: "mappings", title: "Folder mappings" }] },
  {
    group: "Set up",
    items: [
      { id: "profiles", title: "Setup profiles" },
      { id: "settings", title: "AI settings" },
      { id: "tools", title: "Backup & maintenance" },
      { id: "secondBrain", title: "Second brain" },
    ],
  },
  {
    group: "HaryX",
    items: [
      { id: "account", title: "HaryX account" },
      { id: "team", title: "Team" },
      { id: "preferences", title: "App preferences" },
      { id: "about", title: "About & updates" },
    ],
  },
];

/** The sections as menu blocks, each opening the dashboard on it. */
export function sectionMenu(open: (id: string) => unknown): MenuSection[] {
  return DASHBOARD_SECTIONS.map((g) => ({ heading: g.group, items: g.items.map((s) => ({ label: s.title, onpick: () => open(s.id) })) }));
}
