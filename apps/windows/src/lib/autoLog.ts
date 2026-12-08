// The auto-switch log's lines (macOS `AutoLogLine`): each run of routine checks folded into one
// line, "Checked 47 times since 21:00, no switch needed (week 38%, switches at 50%)".

import type { AutoEvent } from "./types";

export interface LogLine {
  event: AutoEvent;
  /** How many routine checks the line stands for (1 for a single event). */
  count: number;
  /** When the run of checks began. */
  since: string | null;
}

const isRoutine = (e: AutoEvent) => e.routine ?? e.kind === "poll";
const ms = (ts: string | null) => (ts ? new Date(ts).getTime() : Number.NaN);

/** Folds each run of consecutive routine checks into one line; `events` in display order. */
export function foldLog(events: readonly AutoEvent[]): LogLine[] {
  const lines: LogLine[] = [];
  let run: AutoEvent[] = [];
  const flush = () => {
    if (run.length === 0) return;
    const decisions = run.filter((e) => e.kind !== "poll");
    const pool = decisions.length ? decisions : run;
    const latest = pool.reduce((a, b) => (ms(b.ts) > ms(a.ts) ? b : a));
    const first = run.reduce((a, b) => (ms(b.ts) < ms(a.ts) ? b : a));
    lines.push({ event: latest, count: decisions.length || run.length, since: first.ts });
    run = [];
  };
  for (const e of events) {
    if (isRoutine(e)) run.push(e);
    else {
      flush();
      lines.push({ event: e, count: 1, since: e.ts });
    }
  }
  flush();
  return lines;
}

/** The line's text: the event's own summary, or the folded run's count and reading. */
export function logSummary(line: LogLine, clock: (ts: string | null) => string): string {
  if (line.count <= 1) return line.event.summary;
  const reading = line.event.reading ? ` (${line.event.reading})` : "";
  return `Checked ${line.count} times since ${clock(line.since)}, no switch needed${reading}`;
}

/** Hour and minute, as macOS `.shortened`: no seconds in a log read at a glance. */
export function logClock(ts: string | null): string {
  if (!ts) return "";
  const d = new Date(ts);
  return Number.isNaN(d.getTime()) ? "" : d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}
