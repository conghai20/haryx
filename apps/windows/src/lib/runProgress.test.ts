import { describe, expect, it } from "vitest";
import { hasDetails, installProgress, signInProgress } from "./runProgress";
import type { LoginView } from "./types";

const view = (over: Partial<LoginView> = {}): LoginView => ({
  id: 1,
  title: "Sign in",
  state: "running",
  message: null,
  text: "",
  url: null,
  awaitingCode: false,
  awaitingAnswer: false,
  token: null,
  install: null,
  antigravity: false,
  ...over,
});

describe("install window progress", () => {
  it("is indeterminate while it starts and installs", () => {
    expect(installProgress(null)).toEqual({ label: "Starting…", phase: "running", value: null });
    expect(installProgress(view({ install: "gemini" }))).toEqual({
      label: "Installing Gemini CLI…",
      phase: "running",
      value: null,
    });
  });

  it("ends full on success, failed on failure, stopped when cancelled", () => {
    expect(installProgress(view({ state: "succeeded", message: "Claude Code is installed." }))).toEqual({
      label: "✓ Claude Code is installed.",
      phase: "done",
      value: 1,
    });
    expect(installProgress(view({ state: "failed", message: "The installer stopped." }))).toEqual({
      label: "⚠ The installer stopped.",
      phase: "failed",
      value: null,
    });
    expect(installProgress(view({ state: "cancelled", message: "Cancelled." })).phase).toBe("stopped");
  });
});

describe("sign-in window progress", () => {
  it("names what the run waits for, a question first", () => {
    expect(signInProgress(null).label).toBe("Starting…");
    expect(signInProgress(view()).label).toBe("Starting Claude Code…");
    expect(signInProgress(view({ antigravity: true })).label).toBe("Starting Antigravity CLI…");
    expect(signInProgress(view({ url: "https://x" })).label).toBe("Waiting for you to sign in in the browser.");
    expect(signInProgress(view({ url: "https://x", awaitingCode: true })).label).toBe(
      "Waiting for the code the sign-in page shows.",
    );
    expect(signInProgress(view({ awaitingCode: true, awaitingAnswer: true })).label).toBe(
      "haryx is asking a question below.",
    );
    expect(signInProgress(view()).phase).toBe("running");
  });

  it("shows the outcome once the run ends", () => {
    expect(signInProgress(view({ state: "failed", message: "Sign-in failed." }))).toEqual({
      label: "⚠ Sign-in failed.",
      phase: "failed",
      value: null,
    });
  });
});

describe("run details", () => {
  it("has no details before any output, unless the run failed", () => {
    expect(hasDetails(null)).toBe(false);
    expect(hasDetails(view({ text: "  \n" }))).toBe(false);
    expect(hasDetails(view({ text: "Downloading…" }))).toBe(true);
    expect(hasDetails(view({ state: "failed" }))).toBe(true);
  });
});
