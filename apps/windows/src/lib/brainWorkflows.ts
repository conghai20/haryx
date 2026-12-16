// The Second brain page's Workflows group: instructions kept in the vault's `_workflows/`, linked
// into this PC's AI agents only after Apply here. Contract packages/contracts/haryx/brain-workflows.json;
// same words as macOS.

export type WorkflowState = "not-applied" | "applied" | "changed" | "invalid";

export interface Workflow {
  name: string;
  description: string | null;
  state: WorkflowState;
  /** The hash of the vault text; Apply passes the one the user was shown. */
  sha256: string | null;
  agentsLinked: string[];
  problem: string | null;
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
    problem: str(o.problem),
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
  invalid: "Invalid",
};

export const EMPTY_TEXT = "No workflows yet. Add a preset, or write one in _workflows/ in your vault.";

/** The vault-relative note `brain_open_note` takes. */
export const workflowNote = (name: string): string => `_workflows/${name}/SKILL.md`;

/** The dialog's title; only a not-applied or a changed workflow has one. */
export function reviewTitle(state: WorkflowState): string {
  return state === "changed" ? "Changes since it was applied on this PC" : "Your AI agents on this PC will follow these steps";
}

/** "Linked to 3 agents", "Not linked to any agent". */
export function linkedText(w: Workflow): string {
  const n = w.agentsLinked.length;
  return n === 0 ? "No agents linked" : `${n} agent${n === 1 ? "" : "s"} linked`;
}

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
