// CI secrets (`haryx ai ci`): the shapes `ai ci status --json` and `ai ci sync|add --json` print
// (contracts: packages/contracts/haryx/ci-status.json, ci-sync.json), read defensively, and the words
// the pane shows for them. Tokens never appear here: the CLI keeps them and pushes through `gh`.

/** One `haryx ai ci` command, checked and turned into argv in the backend (`src-tauri/src/ci.rs`). */
export type CiAction =
  | { action: "status" }
  | {
      action: "add";
      repo: string;
      environment?: string | null;
      secret?: string | null;
      account?: string | null;
      group?: string | null;
      noPush?: boolean;
    }
  | { action: "remove"; target: string; deleteSecret?: boolean }
  | { action: "sync"; target?: string | null; force?: boolean };

export interface CiTarget {
  /** `owner/repo[@env]:SECRET`. */
  id: string;
  repo: string;
  environment: string | null;
  secret: string;
  /** Pinned account's email; null when it follows the best account. */
  account: string | null;
  /** Follows the best account inside this group. */
  group: string | null;
  added: string | null;
  pushedAccount: string | null;
  pushedAt: string | null;
  lastError: string | null;
}

export interface CiAccount {
  number: string;
  email: string;
  credential: "setup_token" | "api_key" | string;
  disabled: boolean;
  groups: string[];
  /** Percent left in the tightest window; null when unknown (an API key has no quota). */
  headroom: number | null;
}

export interface CiStatus {
  targets: CiTarget[];
  accounts: CiAccount[];
}

export type CiResultKind = "pushed" | "unchanged" | "would-push" | "failed";

export interface CiResult {
  target: string;
  result: CiResultKind | string;
  account: string | null;
  previous: string | null;
  error: string | null;
}

export interface CiSync {
  results: CiResult[];
  /** `add` names the target it saved. */
  added: string | null;
}

export interface CiFailure {
  ok: false;
  code: string;
  message: string;
}

export const DEFAULT_SECRET = "CLAUDE_CODE_OAUTH_TOKEN";
export const API_KEY_SECRET = "ANTHROPIC_API_KEY";

// ---- parsing: every field may be missing or odd; a newer CLI may add fields ----

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" && !Array.isArray(v) ? (v as Obj) : {});
const str = (v: unknown): string | null => (typeof v === "string" ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);

/** The backend's `{"ok": false, "code", "message"}`, or null for an answer. */
export function ciFailure(v: unknown): CiFailure | null {
  const o = obj(v);
  if (o.ok !== false) return null;
  return { ok: false, code: str(o.code) ?? "local", message: str(o.message) ?? "" };
}

function parseTarget(v: unknown): CiTarget | null {
  const o = obj(v);
  const id = str(o.id);
  const repo = str(o.repo);
  if (!id || !repo) return null;
  return {
    id,
    repo,
    environment: str(o.environment),
    secret: str(o.secret) ?? DEFAULT_SECRET,
    account: str(o.account),
    group: str(o.group),
    added: str(o.added),
    pushedAccount: str(o.pushedAccount),
    pushedAt: str(o.pushedAt),
    lastError: str(o.lastError),
  };
}

function parseAccount(v: unknown): CiAccount | null {
  const o = obj(v);
  const email = str(o.email);
  if (!email) return null;
  return {
    number: str(o.number) ?? (num(o.number) != null ? String(o.number) : ""),
    email,
    credential: str(o.credential) ?? "",
    disabled: o.disabled === true,
    groups: arr(o.groups).flatMap((g) => (typeof g === "string" ? [g] : [])),
    headroom: num(o.headroom),
  };
}

/** `ai ci status --json`, or null when it is not one (an older haryx, an error). */
export function parseCiStatus(v: unknown): CiStatus | null {
  const o = obj(v);
  if (!Array.isArray(o.targets)) return null;
  return {
    targets: o.targets.map(parseTarget).filter((t): t is CiTarget => t != null),
    accounts: arr(o.accounts).map(parseAccount).filter((a): a is CiAccount => a != null),
  };
}

/** `ai ci sync|add --json`, or null when it is not one. */
export function parseCiSync(v: unknown): CiSync | null {
  const o = obj(v);
  if (!Array.isArray(o.results)) return null;
  const results = o.results.flatMap((r): CiResult[] => {
    const x = obj(r);
    const target = str(x.target);
    const result = str(x.result);
    if (!target || !result) return [];
    return [{ target, result, account: str(x.account), previous: str(x.previous), error: str(x.error) }];
  });
  return { results, added: str(o.added) };
}

// ---- words ----

/** What a target follows: "Most quota left", "Group ci", "Pinned to a@example.com". */
export function followText(t: Pick<CiTarget, "account" | "group">): string {
  if (t.account) return `Pinned to ${t.account}`;
  if (t.group) return `Group ${t.group}`;
  return "Most quota left";
}

/** Where the secret lives, without its name: `acme/app`, `acme/site · prod`. */
export function placeText(t: Pick<CiTarget, "repo" | "environment">): string {
  return t.environment ? `${t.repo} · ${t.environment}` : t.repo;
}

/** The token accounts a secret can carry, in the CLI's order: setup tokens and API keys, enabled. */
export function tokenAccounts(status: CiStatus | null): CiAccount[] {
  return (status?.accounts ?? []).filter((a) => !a.disabled && (a.credential === "setup_token" || a.credential === "api_key"));
}

/** The groups the token accounts belong to, sorted, once each. */
export function accountGroups(accounts: readonly CiAccount[]): string[] {
  return [...new Set(accounts.flatMap((a) => a.groups))].sort((a, b) => a.localeCompare(b));
}

/** "90% left", "API key", "–" for one account. */
export function headroomText(a: CiAccount): string {
  if (a.credential === "api_key") return "API key";
  return a.headroom == null ? "No reading" : `${Math.round(a.headroom)}% left`;
}

/** The secret name the CLI picks when none is given: an API key pin gets ANTHROPIC_API_KEY. */
export function defaultSecret(pinned: CiAccount | null): string {
  return pinned?.credential === "api_key" ? API_KEY_SECRET : DEFAULT_SECRET;
}

/** One line for a sync's results: "2 pushed, 1 failed", "Nothing to push". */
export function syncSummary(sync: CiSync): string {
  if (sync.results.length === 0) return "No targets to sync";
  const count = (kind: string) => sync.results.filter((r) => r.result === kind).length;
  const parts = [
    [count("pushed"), "pushed"],
    [count("unchanged"), "already current"],
    [count("would-push"), "would push"],
    [count("failed"), "failed"],
  ] as const;
  const words = parts.filter(([n]) => n > 0).map(([n, label]) => `${n} ${label}`);
  return words.length ? words.join(", ") : "Nothing to push";
}

/** The first failure's words, for the flash after an action. */
export function firstFailure(sync: CiSync): string | null {
  const failed = sync.results.find((r) => r.result === "failed");
  return failed ? `${failed.target}: ${failed.error ?? "the push failed"}` : null;
}
