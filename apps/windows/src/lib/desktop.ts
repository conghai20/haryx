// Claude Desktop per account (plan: docs/desktop-windows-plan.md), as macOS ClaudeDesktop.target.
// Each account's Desktop runs on its own folder, next to the others; HaryX never quits one.

/** One account's row of `haryx ai desktop status --json`, as the app last read it. */
export interface DesktopRow {
  number: number;
  email: string;
  uuid: string | null;
  folder: string | null;
  folderExists: boolean;
  /** The account the folder last signed into; null is unknown, never a mismatch. */
  signedInUuid: string | null;
  mismatch: boolean;
  /** PIDs of Desktop processes on the folder; null when they could not be read. */
  processIds: number[] | null;
}

/** What Claude Desktop can do for one account. */
export type DesktopTarget = "ready" | "setUp" | "running" | "mismatch" | "unavailable";

export function desktopTarget(number: number, rows: DesktopRow[]): DesktopTarget {
  const r = rows.find((x) => x.number === number);
  if (!r?.folder) return "unavailable";
  if (r.mismatch) return "mismatch";
  if ((r.processIds?.length ?? 0) > 0) return "running";
  return r.folderExists && r.signedInUuid != null ? "ready" : "setUp";
}

/** The card button's title, or null when the account gets no button. */
export function desktopAction(t: DesktopTarget): string | null {
  switch (t) {
    case "setUp":
      return "Set Up Desktop";
    case "ready":
      return "Open Desktop";
    case "running":
      return "Show Desktop";
    default:
      return null;
  }
}

/** The button's tooltip. */
export function desktopHelp(t: DesktopTarget, email: string): string {
  switch (t) {
    case "setUp":
      return `Open Claude Desktop on ${email}'s own folder, to sign in there once`;
    case "running":
      return `Bring ${email}'s Claude Desktop to the front`;
    case "mismatch":
      return `This account's Claude Desktop folder is signed into another account`;
    default:
      return `Open Claude Desktop as ${email}, next to any other account's`;
  }
}
