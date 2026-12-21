// The Second brain page's Workflows group: instructions kept in the vault's `_workflows/`, linked
// into this PC's AI agents only after Apply here. Contract packages/contracts/haryx/brain-workflows.json;
// same words as macOS.

import { parseLastRun, parseSchedule, type WorkflowLastRun, type WorkflowSchedule } from "./brainWorkflowRuns";

export type WorkflowState = "not-applied" | "applied" | "changed" | "invalid";

export interface Workflow {
  name: string;
  description: string | null;
  state: WorkflowState;
  /** The hash of the vault text; Apply passes the one the user was shown. */
  sha256: string | null;
  agentsLinked: string[];
  agentsSkipped: { agent: string; reason: string }[];
  problem: string | null;
  /** Runs by itself during the background sync; null when not scheduled. */
  schedule: WorkflowSchedule | null;
  /** When it runs next (UTC ISO); may be past while waiting for the background sync. */
  nextRun: string | null;
  lastRun: WorkflowLastRun | null;
}

export interface WorkflowPreset {
  name: string;
  title: string;
  description: string;
  added: boolean;
}

/** An AI agent that can draft a workflow; `reason` says why it cannot when not ready. */
export interface WorkflowProvider {
  id: string;
  title: string;
  ready: boolean;
  reason: string | null;
}

export interface WorkflowList {
  workflows: Workflow[];
  presets: WorkflowPreset[];
  providers: WorkflowProvider[];
}

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" ? (v as Obj) : {});
const str = (v: unknown): string | null => (typeof v === "string" ? v : null);
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const STATES: readonly WorkflowState[] = ["not-applied", "applied", "changed", "invalid"];

function parseWorkflow(raw: unknown): Workflow | null {
  const o = obj(raw);
  const name = str(o.name);
  if (!name) return null;
  return {
    name,
    description: str(o.description),
    state: STATES.includes(o.state as WorkflowState) ? (o.state as WorkflowState) : "invalid",
    sha256: str(o.sha256),
    agentsLinked: arr(o.agentsLinked).filter((a): a is string => typeof a === "string"),
    agentsSkipped: arr(o.agentsSkipped).flatMap((x) => {
      const s = obj(x);
      const agent = str(s.agent);
      return agent ? [{ agent, reason: str(s.reason) ?? "" }] : [];
    }),
    problem: str(o.problem),
    schedule: parseSchedule(o.schedule),
    nextRun: str(o.nextRun),
    lastRun: parseLastRun(o.lastRun),
  };
}

function parsePreset(raw: unknown): WorkflowPreset | null {
  const o = obj(raw);
  const name = str(o.name);
  if (!name) return null;
  return { name, title: str(o.title) ?? name, description: str(o.description) ?? "", added: o.added === true };
}

function parseProvider(raw: unknown): WorkflowProvider | null {
  const o = obj(raw);
  const id = str(o.id);
  if (!id) return null;
  return { id, title: str(o.title) ?? id, ready: o.ready === true, reason: str(o.reason) };
}

/** `haryx brain workflow list --json`; what does not parse is left out. */
export function parseWorkflowList(doc: unknown): WorkflowList {
  const o = obj(doc);
  return {
    workflows: arr(o.workflows).map(parseWorkflow).filter((w): w is Workflow => w !== null),
    presets: arr(o.presets).map(parsePreset).filter((p): p is WorkflowPreset => p !== null),
    providers: arr(o.providers).map(parseProvider).filter((p): p is WorkflowProvider => p !== null),
  };
}

/** `workflow diff --json`: the text for a not-applied workflow, `git diff` for a changed one. */
export function parseWorkflowDiff(doc: unknown): string {
  return str(obj(doc).diff) ?? "";
}

export const STATE_LABEL: Record<WorkflowState, string> = {
  "not-applied": "Not applied",
  applied: "Applied",
  changed: "Changed",
  invalid: "Can't apply",
};

export const SECTION_NOTE = "Steps your AI agents follow in this vault. Each reaches this PC's agents only after you apply it here.";
export const EMPTY_TEXT = "No workflows yet. Create one with AI, or write one in _workflows/ in your vault.";
export const BUSY_TITLE = "Wait for the current task to finish";

/** The vault-relative note `brain_open_note` takes. */
export const workflowNote = (name: string): string => `_workflows/${name}/SKILL.md`;

/** The dialog's title; only a not-applied or a changed workflow has one. */
export function reviewTitle(state: WorkflowState): string {
  return state === "changed" ? "Changes since it was applied on this PC" : "Your AI agents on this PC will follow these steps";
}

/** "3 agents linked", with " · 1 skipped" when an agent could not take it. */
export function linkedText(w: Workflow): string {
  const n = w.agentsLinked.length;
  const base = n === 0 ? "No agents linked" : `${n} agent${n === 1 ? "" : "s"} linked`;
  return w.agentsSkipped.length > 0 ? `${base} · ${w.agentsSkipped.length} skipped` : base;
}

/** The tooltip: the agents linked, then "Skipped: <agent> (<reason>)" for each skipped one. */
export function agentsTitle(w: Workflow): string {
  const lines = [w.agentsLinked.join(", ") || "No agents linked", ...w.agentsSkipped.map((s) => `Skipped: ${s.agent} (${s.reason})`)];
  return lines.join("\n");
}

/** A diff line is added, removed or plain context (the CLI strips git's headers). */
export const diffLineKind = (line: string): "add" | "del" | "ctx" => (line.startsWith("+") ? "add" : line.startsWith("-") ? "del" : "ctx");

/** "2:05" */
export const elapsedText = (seconds: number): string => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

export const DELETE_MESSAGE = "The workflow is deleted from your vault, so from every machine at the next sync. Agents on this PC stop following it.";

/** `workflow generate --json`: the draft, written to the vault and not applied. */
export interface GeneratedWorkflow {
  name: string;
  workflow: Workflow;
}

export function parseGenerated(doc: unknown): GeneratedWorkflow | null {
  const o = obj(doc);
  const workflow = parseWorkflow(o.workflow);
  return workflow ? { name: str(o.name) ?? workflow.name, workflow } : null;
}

export const MAX_DESCRIPTION = 4000;
const NAME_RE = /^[a-z0-9][a-z0-9-]{0,63}$/;

/** The same rule the backend applies: lowercase letters, digits and dashes, 1 to 64, no leading dash. */
export const validName = (name: string): boolean => NAME_RE.test(name);

export const validDescription = (text: string): boolean => text.trim().length >= 1 && [...text.trim()].length <= MAX_DESCRIPTION;

export const providerNotice = (title: string): string =>
  `${title} reads your vault to learn how it is organised. Your notes are sent to ${title}.`;

export const NO_PROVIDER_TEXT = "Create with AI needs Claude Code or Codex on this PC.";
