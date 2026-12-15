// The signed-in sections, in sidebar order. The hash names the section (#usage); an empty or
// unknown hash opens the Overview.
export const SECTIONS = [
  { id: "overview", label: "Overview", needsUnlock: true },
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
  return SECTIONS.find((s) => s.id === hash.replace(/^#/, ""))?.id ?? "overview";
}
