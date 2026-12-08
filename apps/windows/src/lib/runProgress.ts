// The progress row of the install and sign-in windows: the step a run is on, in words, and how its
// staff draws. Neither the installers nor `haryx ai login` report a step count or a percent, so a
// running run is indeterminate; a finished one is a full (done), red (failed) or empty (stopped) staff.
import { installingText } from "./install";
import type { LoginView } from "./types";

export type RunPhase = "running" | "done" | "failed" | "stopped";

export interface RunProgress {
  /** The current step, or the run's outcome once it ends. */
  label: string;
  phase: RunPhase;
  /** 0…1 when the share done is known, else null (an indeterminate staff). */
  value: number | null;
}

/** The outcome of a finished run, with the glyph the windows have always shown. */
function outcome(run: LoginView): RunProgress {
  const message = run.message ?? "";
  if (run.state === "succeeded") return { label: `✓ ${message}`, phase: "done", value: 1 };
  if (run.state === "failed") return { label: `⚠ ${message}`, phase: "failed", value: null };
  return { label: message, phase: "stopped", value: null };
}

/** The install window: "Starting…", then "Installing Claude Code…", then the outcome. */
export function installProgress(run: LoginView | null): RunProgress {
  if (!run || run.state === "running") {
    return { label: run?.install ? installingText(run.install) : "Starting…", phase: "running", value: null };
  }
  return outcome(run);
}

/** The sign-in window: what the run waits for (a question, a code, the browser), then the outcome. */
export function signInProgress(run: LoginView | null): RunProgress {
  if (!run) return { label: "Starting…", phase: "running", value: null };
  if (run.state !== "running") return outcome(run);
  const label = run.awaitingAnswer
    ? "haryx is asking a question below."
    : run.awaitingCode
      ? "Waiting for the code the sign-in page shows."
      : run.url
        ? "Waiting for you to sign in in the browser."
        : run.antigravity
          ? "Starting Antigravity CLI…"
          : "Starting Claude Code…";
  return { label, phase: "running", value: null };
}

/** The details disclosure shows once a run has output or has failed; a failure opens it. */
export function hasDetails(run: LoginView | null): boolean {
  return !!run && (run.text.trim() !== "" || run.state === "failed");
}
