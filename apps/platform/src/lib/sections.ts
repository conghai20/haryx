// The signed-in sections, in tab order. The hash names the section (#usage); an unknown hash opens
// Accounts.
export const SECTIONS = [
  { id: "accounts", label: "Accounts", needsUnlock: true },
  { id: "usage", label: "Usage", needsUnlock: true },
  { id: "profiles", label: "Profiles", needsUnlock: true },
  { id: "team", label: "Team", needsUnlock: false },
  { id: "machines", label: "Machines", needsUnlock: false },
  { id: "privacy", label: "Privacy", needsUnlock: false },
] as const;

export type Section = (typeof SECTIONS)[number];
export type SectionId = Section["id"];

export function sectionFromHash(hash: string): SectionId {
  return SECTIONS.find((s) => s.id === hash.replace(/^#/, ""))?.id ?? "accounts";
}

type GateState = "loading" | "error" | "syncOff" | "locked" | "unlocking" | "decoding" | "decodeFailed" | "ready";

/**
 * What the hero shows on a phone, where it stacks above the sections: the full hero on Accounts,
 * and on any section that is waiting on the hero's gate (the passphrase form, Sync off, a failed
 * load), so the one action is on screen; elsewhere a one-line summary.
 */
export function phoneHero(section: SectionId, state: GateState): "full" | "compact" {
  if (section === "accounts") return "full";
  const gated = state !== "ready" && state !== "loading" && state !== "decoding";
  if (!gated) return "compact";
  if (section === "team") return state === "syncOff" ? "full" : "compact";
  return SECTIONS.find((s) => s.id === section)!.needsUnlock ? "full" : "compact";
}
