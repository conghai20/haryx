// Teams for the dashboard: your teams, the selected team's members, invites and shares, and the
// commands that change them. Everything goes through `api.team` (one checked `haryx team` command at
// a time); the macOS app's `TeamModel` does the same.
import { api } from "./api";
import { haryxAccount } from "./haryx.svelte";
import {
  adminTeams,
  findMe,
  isShareable,
  parseInviteCreated,
  parseJoinResult,
  parseTeamDetail,
  parseTeamList,
  teamErrorMessage,
  teamFailure,
  type InviteCreated,
  type JoinResult,
  type TeamAction,
  type TeamDetail,
  type TeamList,
  type TeamMember,
  type TeamSummary,
} from "./team";
import type { Account } from "./types";

/** A command's answer: the value, or the plain words for why it failed. */
export type Outcome<T> = { ok: true; value: T } | { ok: false; error: string };

class Teams {
  list = $state<TeamList | null>(null);
  selectedTeamId = $state<string | null>(null);
  detail = $state<TeamDetail | null>(null);
  /** Why the list or the selected team could not be read. */
  error = $state<string | null>(null);
  loading = $state(false);
  working = $state(false);

  adminTeams = $derived<TeamSummary[]>(this.list ? adminTeams(this.list) : []);
  /** You, in the selected team (`myUserId`). */
  me = $derived<TeamMember | null>(this.detail ? findMe(this.detail, this.list?.fingerprint ?? null) : null);
  isAdmin = $derived(this.detail?.role === "admin");
  /** The account whose Share dialog is open (any card, menu or inspector can ask for it). */
  shareRequest = $state<Account | null>(null);

  /** Whether `a` gets a Share action: your own token slot, signed in, and an active admin of a team. */
  offersShare(a: Account): boolean {
    return haryxAccount.signedIn && this.adminTeams.length > 0 && isShareable(a);
  }

  async #call<T>(action: TeamAction, parse: (v: unknown) => T | null): Promise<Outcome<T>> {
    try {
      const answer = await api.team(action);
      const failure = teamFailure(answer);
      if (failure) return { ok: false, error: teamErrorMessage(failure) };
      const value = parse(answer);
      return value == null ? { ok: false, error: "haryx gave an answer HaryX can't read. Update haryx." } : { ok: true, value };
    } catch (e) {
      return { ok: false, error: String(e) };
    }
  }

  /** Read your teams (signed in only); keeps the selection when the team is still there. */
  async reload() {
    if (!haryxAccount.signedIn) {
      this.list = null;
      this.detail = null;
      return;
    }
    this.loading = true;
    const r = await this.#call({ action: "list" }, parseTeamList);
    this.loading = false;
    if (!r.ok) {
      this.error = r.error;
      return;
    }
    this.error = null;
    this.list = r.value;
    const ids = r.value.teams.map((t) => t.teamId);
    if (!this.selectedTeamId || !ids.includes(this.selectedTeamId)) this.selectedTeamId = ids[0] ?? null;
    await this.loadDetail();
  }

  async select(teamId: string) {
    this.selectedTeamId = teamId;
    this.detail = null;
    await this.loadDetail();
  }

  /** The selected team's detail. A pending member can't read it yet: that is not an error. */
  async loadDetail() {
    const id = this.selectedTeamId;
    const summary = this.list?.teams.find((t) => t.teamId === id);
    if (!id || !summary || summary.status !== "active") {
      this.detail = null;
      return;
    }
    const r = await this.members(id);
    if (this.selectedTeamId !== id) return;
    if (r.ok) {
      this.detail = r.value;
      this.error = null;
    } else {
      this.error = r.error;
    }
  }

  /** Any team's detail, for the Share dialog. */
  members(teamId: string): Promise<Outcome<TeamDetail>> {
    return this.#call({ action: "show", team: teamId }, parseTeamDetail);
  }

  async #working<T>(run: () => Promise<Outcome<T>>, after: "detail" | "list" | "none" = "detail"): Promise<Outcome<T>> {
    this.working = true;
    try {
      const r = await run();
      if (r.ok && after === "detail") await this.loadDetail();
      if (r.ok && after === "list") await this.reload();
      return r;
    } finally {
      this.working = false;
    }
  }

  /** A `{"ok": true}` command on the selected team. */
  #onSelected(make: (team: string) => TeamAction, after: "detail" | "list" | "none" = "detail"): Promise<Outcome<true>> {
    const team = this.selectedTeamId;
    if (!team) return Promise.resolve({ ok: false, error: "Pick a team first." });
    return this.#working(() => this.#call(make(team), () => true as const), after);
  }

  async create(name: string, label: string): Promise<Outcome<TeamDetail>> {
    const r = await this.#working(() => this.#call({ action: "create", name, label }, parseTeamDetail), "none");
    if (r.ok) {
      this.selectedTeamId = r.value.teamId;
      await this.reload();
    }
    return r;
  }

  /** Join with a code, an invite link, or an email invite's id. An admin then approves you. */
  async join(code: string, label: string): Promise<Outcome<JoinResult>> {
    const r = await this.#working(() => this.#call({ action: "join", code, label }, parseJoinResult), "none");
    if (r.ok) {
      this.selectedTeamId = r.value.teamId;
      await this.reload();
    }
    return r;
  }

  invite(email: string | null): Promise<Outcome<InviteCreated>> {
    const team = this.selectedTeamId;
    if (!team) return Promise.resolve({ ok: false, error: "Pick a team first." });
    return this.#working(() => this.#call({ action: "invite", team, email }, parseInviteCreated));
  }

  revokeInvite = (invite: string) => this.#onSelected((team) => ({ action: "revokeInvite", team, invite }));
  approve = (member: string) => this.#onSelected((team) => ({ action: "approve", team, member }));
  remove = (member: string) => this.#onSelected((team) => ({ action: "remove", team, member }), "list");
  setRole = (member: string, admin: boolean) => this.#onSelected((team) => ({ action: "role", team, member, admin }));
  rename = (name: string) => this.#onSelected((team) => ({ action: "rename", team, name }), "list");
  leave = () => this.#leaving({ action: "leave" });
  delete = () => this.#leaving({ action: "delete" });
  unshare = (account: string) => this.#onSelected((team) => ({ action: "unshare", team, account, from: null }));
  rotate = (account: string) =>
    this.#onSelected((team) => ({ action: "rotate", team, account }));

  async #leaving(verb: { action: "leave" | "delete" }): Promise<Outcome<true>> {
    const r = await this.#onSelected((team) => ({ ...verb, team }), "none");
    if (r.ok) {
      this.selectedTeamId = null;
      this.detail = null;
      await this.reload();
    }
    return r;
  }

  /** Share an account. No `to` means everyone, including members approved later. */
  share(account: string, team: string, to: string[] | null, acceptRisk: boolean): Promise<Outcome<true>> {
    return this.#working(
      () => this.#call({ action: "share", team, account, to: to ?? [], acceptRisk }, () => true as const),
      team === this.selectedTeamId ? "detail" : "none",
    );
  }
}

export const teams = new Teams();
