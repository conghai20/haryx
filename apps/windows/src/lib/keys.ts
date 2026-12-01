// The dashboard's keyboard model, matching the macOS app's Go and Account menus:
// Ctrl+1..9 opens the nth sidebar pane, Ctrl+] switches to the next account, Ctrl+Shift+] to the
// one with the most headroom, Ctrl+R or F5 refreshes. Lists move with the arrows, Home and End.

export type DashboardShortcut =
  | { kind: "pane"; index: number }
  | { kind: "switch"; strategy?: "best" }
  | { kind: "refresh" };

/** The dashboard command a key press asks for, or null. Ctrl+Alt is AltGr on many layouts, so it never counts. */
export function dashboardShortcut(e: KeyboardEvent): DashboardShortcut | null {
  if (e.key === "F5" && !e.ctrlKey && !e.altKey && !e.metaKey) return { kind: "refresh" };
  if (!e.ctrlKey || e.altKey || e.metaKey) return null;
  const digit = /^Digit([1-9])$/.exec(e.code);
  if (digit && !e.shiftKey) return { kind: "pane", index: Number(digit[1]) - 1 };
  if (e.code === "BracketRight") return e.shiftKey ? { kind: "switch", strategy: "best" } : { kind: "switch" };
  if (e.code === "KeyR" && !e.shiftKey) return { kind: "refresh" };
  return null;
}

/** Where focus goes in a list of `count` items from `index` on `key`, or null when the key doesn't move it. */
export function rovingTarget(key: string, index: number, count: number): number | null {
  if (count <= 0) return null;
  switch (key) {
    case "ArrowDown":
      return (index + 1) % count;
    case "ArrowUp":
      return (index - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}

/** An id-safe form of a label ("Set up" -> "set-up"). */
export function slug(label: string): string {
  return label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}
