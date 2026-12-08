// The auto-switch rule every provider shows in the same words and controls (DESIGN.md "Auto-switch
// rule"): "Switch away at" a percent, a stepper inside the provider's range, and a Tide Staff preview
// with the line where it switches. Wake's weekly cap uses the same preview. Same values as macOS
// (HaryXCore/ThresholdRule.swift).
import { THRESHOLD_MAX, THRESHOLD_MIN, THRESHOLD_STEP } from "./codex";

export interface ThresholdRule {
  min: number;
  max: number;
  step: number;
}

/** Claude's `autoswitch.threshold`: the CLI takes 50 to 99.9. */
export const CLAUDE_RULE: ThresholdRule = { min: 50, max: 99.9, step: 1 };
/** Codex's threshold: the CLI takes 50 to 100 in steps of 5. */
export const CODEX_RULE: ThresholdRule = { min: THRESHOLD_MIN, max: THRESHOLD_MAX, step: THRESHOLD_STEP };
/** Wake's "skip at weekly use" cap. */
export const WAKE_CAP_RULE: ThresholdRule = { min: 50, max: 100, step: 5 };

/** "90", "99.9". */
export function figure(pct: number): string {
  return Number.isInteger(pct) ? String(pct) : pct.toFixed(1);
}

/** "50–99.9%": the range as the row's caption states it. */
export function rangeText(rule: ThresholdRule): string {
  return `${figure(rule.min)}–${figure(rule.max)}%`;
}

/** `pct` kept inside the rule's range. */
export function clampThreshold(rule: ThresholdRule, pct: number): number {
  return Math.min(Math.max(pct, rule.min), rule.max);
}

/** One stepper press from `pct`: up or down by the step, kept in range (99 + 1 lands on 99.9). */
export function stepThreshold(rule: ThresholdRule, pct: number, direction: 1 | -1): number {
  return Math.round(clampThreshold(rule, pct + direction * rule.step) * 10) / 10;
}

export type PreviewTier = "live" | "warn" | "limit";

/** The preview's fill by the Three-Step Fill Rule against the line: red at the limit, amber at or
 *  past the line (or past 85%), cyan below it. */
export function previewTier(pct: number, line: number): PreviewTier {
  if (pct >= 100) return "limit";
  if (pct >= line || pct >= 85) return "warn";
  return "live";
}

/** "Now 42% on Work · switches at 90%", or the line alone with no reading. `verb` is "switches" or "skips". */
export function previewCaption(pct: number | null, account: string | null, line: number, verb: string): string {
  const at = `${verb} at ${figure(line)}%`;
  if (pct == null) return `No reading yet · ${at}`;
  return `Now ${Math.round(pct)}%${account ? ` on ${account}` : ""} · ${at}`;
}
