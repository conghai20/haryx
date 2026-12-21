// Running an applied workflow: now (`haryx brain workflow run`) or by itself during the background
// sync (`workflow schedule`). The fields `schedule`, `nextRun` and `lastRun` of
// packages/contracts/haryx/brain-workflows.json; same words as macOS.

export type Repeat = "daily" | "weekly" | "hours";
export type Weekday = "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun";

export interface WorkflowSchedule {
  provider: string;
  repeat: Repeat;
  /** "HH:MM" on this PC's clock, for daily and weekly. */
  time: string | null;
  weekday: Weekday | null;
  hours: number | null;
  since: string | null;
}

export interface WorkflowLastRun {
  at: string;
  provider: string | null;
  scheduled: boolean;
  note: string | null;
  error: string | null;
}

/** What the schedule control sends (`BrainAction` `workflowSchedule`); null turns it off. */
export type ScheduleWhen =
  | { repeat: "daily"; provider: string; at: string }
  | { repeat: "weekly"; provider: string; day: Weekday; at: string }
  | { repeat: "hours"; provider: string; hours: number };

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" ? (v as Obj) : {});
const str = (v: unknown): string | null => (typeof v === "string" ? v : null);

export const WEEKDAYS: readonly Weekday[] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const REPEATS: readonly Repeat[] = ["daily", "weekly", "hours"];
const DAY_NAME: Record<Weekday, string> = { mon: "Monday", tue: "Tuesday", wed: "Wednesday", thu: "Thursday", fri: "Friday", sat: "Saturday", sun: "Sunday" };
const SHORT_DAY = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const SHORT_MONTH = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
export const MIN_HOURS = 1;
export const MAX_HOURS = 24;
const TIME_RE = /^([01]\d|2[0-3]):[0-5]\d$/;

export const dayName = (d: Weekday): string => DAY_NAME[d];
export const validTime = (t: string): boolean => TIME_RE.test(t);
export const validHours = (n: number): boolean => Number.isInteger(n) && n >= MIN_HOURS && n <= MAX_HOURS;

export function parseSchedule(raw: unknown): WorkflowSchedule | null {
  const o = obj(raw);
  const provider = str(o.provider);
  const repeat = REPEATS.find((r) => r === o.repeat);
  if (!provider || !repeat) return null;
  const weekday = WEEKDAYS.find((d) => d === o.weekday) ?? null;
  return { provider, repeat, time: str(o.time), weekday, hours: typeof o.hours === "number" ? o.hours : null, since: str(o.since) };
}

export function parseLastRun(raw: unknown): WorkflowLastRun | null {
  const o = obj(raw);
  const at = str(o.at);
  if (!at) return null;
  return { at, provider: str(o.provider), scheduled: o.scheduled === true, note: str(o.note), error: str(o.error) };
}

/** `workflow run --json`: the note the answer was saved as. */
export const parseRunNote = (doc: unknown): string | null => str(obj(doc).note);

/** "Mon 28 Dec 08:00" in this PC's time zone; null when not a time. */
export function localTime(iso: string): string | null {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return null;
  const hm = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  return `${SHORT_DAY[d.getDay()]} ${d.getDate()} ${SHORT_MONTH[d.getMonth()]} ${hm}`;
}

/** "every Monday at 08:00", "every day at 08:00", "every 6 hours". */
export function repeatText(s: Pick<WorkflowSchedule, "repeat" | "time" | "weekday" | "hours">): string {
  if (s.repeat === "hours") return s.hours === 1 ? "every hour" : `every ${s.hours ?? "?"} hours`;
  const at = s.time ?? "?";
  return s.repeat === "weekly" ? `every ${s.weekday ? dayName(s.weekday) : "week"} at ${at}` : `every day at ${at}`;
}

/** "Runs every Monday at 08:00 with Claude Code · next Mon 28 Dec 08:00". */
export function scheduleLine(s: WorkflowSchedule, providerTitle: string, nextRun: string | null, now: Date = new Date()): string {
  const base = `Runs ${repeatText(s)} with ${providerTitle}`;
  if (!nextRun) return base;
  const due = new Date(nextRun).getTime() <= now.getTime();
  const next = due ? "due now" : localTime(nextRun);
  return next ? `${base} · next ${next}` : base;
}

/** "Last run Mon 21 Dec 08:00: saved inbox/…md", or "…: failed: <error>". */
export function lastRunLine(r: WorkflowLastRun): string {
  const head = `Last run ${localTime(r.at) ?? r.at}`;
  if (r.error) return `${head}: failed: ${r.error}`;
  return r.note ? `${head}: saved ${r.note}` : head;
}

export const savedText = (note: string): string => `Saved ${note}`;

export const RUN_NOTE = "Runs are read-only: the agent reads your vault and its answer is saved as a note in inbox/. Your notes are sent to the provider.";
export const NEEDS_BACKGROUND_SYNC = "Scheduled runs need Background sync on: turn it on under Sync.";
export const CHOOSE_PROVIDER = "Choose a provider to run it with.";

/** The control's choice to send, or null for Off; refuses a bad time or hours count. */
export function scheduleWhen(
  repeat: Repeat | "off",
  provider: string,
  at: string,
  day: Weekday,
  hours: number,
): ScheduleWhen | null | "invalid" {
  if (repeat === "off") return null;
  if (!provider) return "invalid";
  if (repeat === "hours") return validHours(hours) ? { repeat, provider, hours } : "invalid";
  if (!validTime(at)) return "invalid";
  return repeat === "weekly" ? { repeat, provider, day, at } : { repeat, provider, at };
}

/** Whether the control's choice differs from the saved schedule. */
export function scheduleChanged(saved: WorkflowSchedule | null, when: ScheduleWhen | null): boolean {
  if (!saved || !when) return saved !== when;
  if (saved.provider !== when.provider || saved.repeat !== when.repeat) return true;
  if (when.repeat === "hours") return saved.hours !== when.hours;
  if (when.repeat === "weekly" && saved.weekday !== when.day) return true;
  return saved.time !== when.at;
}
