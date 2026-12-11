# Team share: an admin shares token accounts with members — plan

Status: **shipped** in 0.3.7 (2026-12-03, PR #14) on all surfaces; not yet run end to end against a deployed API.

## Decisions

Taken with the owner on 2026-12-03:

| Topic | Decision |
|---|---|
| What can be shared | **Every token kind**: setup tokens (Pro/Max) and Console API keys. Never a browser login. |
| Terms risk | Anthropic's Consumer Terms treat a Pro/Max account as personal; using one person's token from another person's machine can get the account suspended. HaryX does not block it. It shows a warning the admin must confirm before the first share of a setup token, and the risk stays with the admin. |
| Roadmap | Reverses "Team view receives metadata only, never credentials" (`roadmap.md`). Credentials travel **end to end encrypted to each member**; the server still holds ciphertext only. |
| Invites | **By email and by code/link**, both. |
| Usage | **One shared poll schedule per shared account across the team** ships in the first release, not later. |

## Problem

A team admin holds setup tokens and API keys and wants members to use them from HaryX. Today the
only path is copying the token by hand: no revoke, no rotation, no record of who holds what, and
every member polls usage on their own, so a team of five burns the account's ~28-30 usage requests
an hour (`poll_policy.rs`) and every machine runs into 429s.

## What exists to build on

- Every HaryX user has one age X25519 identity, the sync key, wrapped by their passphrase
  (`cli/crates/haryx-core/src/sync/crypto.rs`). Every machine of the user that unlocked sync holds it.
- `credential` sync rows already carry a setup token or API key between one user's machines
  (`sync/sources.rs`). Org-less setup tokens are matched by email (0.3.1).
- `usage` sync rows share one poll schedule, one 429 state and one ledger per account between one
  user's machines (`usage_share/`, [usage-share-plan.md](usage-share-plan.md)).
- The server knows users by Keycloak `sub` only (`0002_users.sql`); it stores no email.

The team feature reuses each of these at team scope instead of inventing a second scheme.

## Design

### 1. Public recipients

The client publishes the recipient (public half) of the user's sync key:
`user_recipients(user_id, recipient, fingerprint, updated_at)`. Published once sync is unlocked;
replaced if the user resets their sync key, which also marks their team shares stale (section 6).

Joining a team requires sync to be set up, because shares are encrypted to that key.

**Fingerprint:** a short code derived from the recipient, shown to the member in their Team pane
and to the admin when approving. A server that swapped recipients would show a different code;
comparing them out of band is offered, not forced.

### 2. Tables (`0006_teams.sql`)

| Table | Columns | Notes |
|---|---|---|
| `teams` | `team_id`, `name`, `created_by`, `created_at` | name is plaintext (shown in invites and emails) |
| `team_members` | `team_id`, `user_id`, `role` (`admin`/`member`), `label`, `status` (`pending`/`active`), `joined_at` | at least one admin per team, enforced on remove/demote |
| `team_invites` | `invite_id`, `team_id`, `code_hash`, `email` (nullable), `expires_at`, `max_uses`, `uses`, `created_by` | email invites have `max_uses = 1` |
| `team_keys` | `team_id`, `user_id`, `epoch`, `wrapped` | the team key (section 5) wrapped to each active member |
| `team_shares` | `team_id`, `member_id`, `share_id`, `body`, `version`, `updated_at` | `body` is age ciphertext to the member's recipient |
| `team_rows` | `team_id`, `kind` (`usage`), `key`, `body`, `version`, `updated_at` | the team-scoped usage rows, same CAS rules as `sync_rows` |

Caps by trigger, as in `0003_sync.sql`: 20 members per team, 5 teams per user, 100 shares per team.
`on delete cascade` from `users`, so account deletion removes a user's memberships and shares; the
export (`internal/export`) includes the user's teams and memberships.

### 3. Invites

**By code/link:** the admin runs `haryx team invite` and gets a code and a
`https://haryx.wecoap.com/platform/join/<code>` link (default: 7 days, 10 uses). The server stores
only the code's hash.

**By email:** `haryx team invite --email a@b.com`. The server stores the email on the invite row and
sends one message from `no-reply@wecoap.com` (the SMTP account Keycloak already uses) with the
link. The invite is open to whoever signs in with that email **verified** (`email` +
`email_verified` claims, which the API does not read today; `auth.go` gains them). The member also
sees it in their Team pane without the email. The email is deleted from the row when the invite is
accepted, revoked or expires; HaryX keeps no address book.

**Joining:** `haryx team join <code>` or accepting an email invite sets the member `pending` with a
label they type. The admin approves (`haryx team approve`), seeing label and fingerprint. An email
invite accepted by the verified address may skip approval (`--auto-approve`, default on for email
invites, off for codes, since a code can leak).

**Privacy and Law 91/2025:** storing an invitee's email is new processing of a person who has not
signed up yet. The Privacy page and the consent text gain a "team invites" purpose, and the
compliance checklist in `sso-platform-plan.md` gets a line for it.

### 4. Shares

`haryx team share <account> --to <member…|all>`:

- only token accounts (`setup-token`, `api-key`); a browser login is refused, because its token
  renews and is bound to one refresh chain;
- the first share of a setup token shows the terms warning and needs `--accept-risk` (CLI) or a
  confirm (apps);
- the body, encrypted per member: `{email, org, kind, token, alias, sharedByLabel, teamId, shareId,
  rotatedAt}`;
- `--to all` also covers members who join later: approving a member makes the admin's client
  encrypt every `all` share to them on its next sync (the server can't, it holds no plaintext).
  Until an admin client runs, the new member sees "waiting for an admin to come online".

### 5. Team key and shared usage

Each team has an age identity, the **team key**, wrapped to every active member's recipient in
`team_keys` with an `epoch`. Shared accounts' usage rows live in `team_rows`, encrypted to the team
key, using the existing `usage_share` row format and merge (`UsageStore::merge_peer`). A shared
account therefore has one plan, one `backoffUntil`, one ledger and one `HOURLY_REQUEST_CAP` across
every member's machine, exactly as across one user's machines today.

`usage_share` gains a scope: the user scope for own accounts, the team scope for shared ones. No
second implementation.

Removing a member rotates the team key: an admin client creates epoch + 1, wraps it to the
remaining members and re-encrypts the team rows. Rows at an older epoch are dropped on read.

### 6. On a member's machines

- On each sync, pull `team_shares` for this user, open them with the sync key, and create or update
  a slot flagged `shared: {teamId, shareId}`.
- A shared slot is read-only: token, email and org can't be edited; alias, priority, threshold and
  disabled are local (synced in the member's own `account` row as for any account).
- A shared slot is **never written to the member's `credential` rows**; every one of their machines
  gets it from `team_shares` instead, so a revoke reaches all of them.
- A share the server no longer lists removes the slot (and its Claude config dir credentials) on
  the next sync; if it was the active account, auto-switch moves off it first, as for a disabled
  account.
- A member leaving a team (`haryx team leave`) drops all its slots.

### 7. Revoke and rotate

- `haryx team unshare <account> [--from member]` and `haryx team remove <member>` delete the share
  rows; slots disappear on each member machine's next sync.
- The UI states the limit plainly: a member who held the token could have copied it. A real revoke
  is **Rotate**: the admin makes a new setup token (or API key), revokes the old one at Anthropic,
  and `haryx team rotate <account>` re-encrypts the new token to every current holder. Rotate is
  offered right after every remove.

### 8. Permissions (server)

| Action | Who |
|---|---|
| create team | any signed-in user (becomes admin) |
| invite, approve, remove, promote/demote, rename, delete team | admin |
| write `team_shares`, `team_keys` | admin, and only for active members |
| read own `team_shares`, own `team_keys`, `team_rows`, member list | active member |
| write `team_rows` (`usage`) | active member |
| leave | member (not the last admin) |

Every handler checks membership and role in the same query that touches the row; tests cover each
row of this table, including pending members reading nothing.


## Contract

This section is the shared contract every surface builds against. JSON is camelCase, times are
RFC 3339, ids are UUIDs, errors are `{"error": "<code>"}` as elsewhere in the API. Fixtures live in
`packages/contracts/haryx/team-*.json`.

### Crypto

- **Recipient**: the age X25519 recipient (`age1…`) of the user's sync key.
- **Fingerprint**: first 16 hex chars of SHA-256 over the recipient string, shown as four groups
  of four separated by spaces (`3f0c 6a52 6a3e 4d2b`). Computed by every client; the server
  stores the client's value but clients recompute it from `recipient` and show a mismatch as an error.
- **Share body**: base64 of binary age ciphertext (as `SyncKey::seal`) to one member's
  recipient, of the JSON `{"v":1,"teamId","shareId","kind":"setup-token"|"api-key","email","org",
  "token","alias","sharedBy","scope":"all"|"members","rotatedAt"}`. `org` may be null.
- **Team key**: a fresh age X25519 identity per epoch. `team_keys.wrapped` is base64 of the age
  encryption of the identity's secret string to one member's recipient.
- **Team rows**: `usage` rows exactly as the user-scope `usage` rows (`usage_share/row.rs`), sealed to
  the team key's recipient; row key = `usage_share` row key computed with the team key.

### HTTP (all under `/api/v1`, signed in, sync consent required)

| Method and path | Who | Body / answer |
|---|---|---|
| `PUT /me/recipient` | any | `{recipient, fingerprint}` → `204`. Replacing a different recipient deletes every share and team key addressed to the user (they can't open them any more). |
| `GET /teams` | any | `{teams:[{teamId,name,role,status,epoch,memberCount}], invites:[{inviteId,teamId,teamName,invitedBy,expiresAt}]}`; `invites` are open email invites matching the caller's verified email |
| `POST /teams` | any | `{name,label}` → `201` team as in `GET /teams/{team}`; caller is active admin |
| `GET /teams/{team}` | active member | `{teamId,name,epoch,role,members:[{userId,label,role,status,recipient,fingerprint,joinedAt,hasKey}],invites:[…admin only…]}` |
| `PATCH /teams/{team}` | admin | `{name}` |
| `DELETE /teams/{team}` | admin | deletes everything of the team |
| `POST /teams/{team}/invites` | admin | `{email?,expiresInDays? (1–30, default 7),maxUses? (1–50, default 10; 1 with email)}` → `201 {inviteId,code,link,email,expiresAt,maxUses,uses,emailed}`. `code` is returned only here. |
| `DELETE /teams/{team}/invites/{invite}` | admin | revoke; clears email |
| `POST /teams/join` | any with a recipient | `{code}` or `{inviteId}` (email invite), and `{label}` → `{teamId,name,status:"pending"}`. Errors: `invite_invalid` (unknown, expired, used up, revoked, or email mismatch/unverified), `no_recipient`, `already_member`, `limit`. |
| `POST /teams/{team}/members/{user}/approve` | admin | pending → active |
| `PATCH /teams/{team}/members/{user}` | admin | `{role}`; `last_admin` if it would leave none |
| `DELETE /teams/{team}/members/{user}` | admin, or the user themself (leave) | deletes their shares and key; `last_admin` if the last admin leaves |
| `GET /teams/{team}/shares` | active member | `[{shareId,memberId,scope,version,updatedAt,body?}]`: admins see every row, `body` only on their own; members see only their own rows, with `body` |
| `PUT /teams/{team}/shares/{share}/{member}` | admin, member active | `{scope,body}` → row; upsert |
| `DELETE /teams/{team}/shares/{share}` | admin | every member's row of the share, and its label |
| `GET /teams/{team}/share-labels` | active member | `[{shareId,label,epoch,version,updatedAt}]`: admins every label, members those of the shares they hold. `label` is age ciphertext to the team key of `epoch`, of `{v:1,shareId,kind,email,org,alias,sharedBy}` (no token; `docs/team-shares-web-plan.md`) |
| `PUT /teams/{team}/share-labels/{share}` | admin | `{label,epoch}` → the label; upsert. `version_mismatch` unless `epoch` is current; `not_found` if the share has no row. A label goes with its share's last row. |
| `DELETE /teams/{team}/shares/{share}/{member}` | admin | one row |
| `GET /teams/{team}/keys/me` | active member | `{epoch,wrapped}` or `404 no_key` |
| `PUT /teams/{team}/keys` | admin | `{epoch, wrapped:{userId:body}}`: `epoch` must be current+1 (rotate) or current (add members' wraps). A new epoch deletes all older keys, all `team_rows` and all share labels. `version_mismatch` otherwise. |
| `GET /teams/{team}/rows?kind=usage` | active member | rows as `/sync/rows` |
| `POST /teams/{team}/rows`, `PUT /teams/{team}/rows/{kind}/{key}` (If-Match), `DELETE /teams/{team}/rows/{kind}/{key}` | active member | as `/sync/rows`, `kind` is only `usage` |

Email: when `HARYX_SMTP_HOST`, `HARYX_SMTP_PORT`, `HARYX_SMTP_USER`, `HARYX_SMTP_PASSWORD`,
`HARYX_MAIL_FROM` are set, the API sends the invite mail; otherwise `emailed: false` and the link is
for the admin to send. Invite link: `https://haryx.wecoap.com/platform/join/<code>`; for email
invites the link carries `?invite=<inviteId>` instead of a code.

### CLI

`haryx team …`; `--team <id|name>` (teamId or exact name) may be left out when the user is in exactly one team. Every
command takes `--json`.

| Command | `--json` |
|---|---|
| `team list` | `team-list.json`: `{fingerprint, teams:[…GET /teams…], invites:[…]}` |
| `team show` | `team-show.json`: `GET /teams/{team}` plus `myUserId` (the caller's userId) and `shares:[{shareId,email,kind,scope,members:[userId]}]` from the caller's own copies (a member: the shares they hold, `members` just them) |
| `team create <name> --label <me>` | the new team |
| `team invite [--email E] [--days N] [--uses N]` | the invite answer |
| `team join <code|link|inviteId> --label <me>` | join answer |
| `team revoke <inviteId>` | `{"ok":true}` |
| `team approve <member>`, `team remove <member>`, `team role <member> admin|member`, `team leave`, `team rename <name>`, `team delete` | `{"ok":true}` |
| `team share <account> [--to <member>…] [--accept-risk]` | `{shareId, members:[userId]}`; no `--to` = all; setup tokens need `--accept-risk` or `terms_unconfirmed` |
| `team unshare <account> [--from <member>]` | `{"ok":true}` |
| `team rotate <account>` | re-encrypts the account's current token to every holder: `{shareId, members}` |

`<member>` is a userId, a unique userId prefix, or a label. `<account>` as in other commands, which includes the account's email.

`haryx list --json` accounts gain `shared`: `null`, or `{teamId, teamName, sharedBy}` on a slot
that came from a team. `sync` reports gain `team: {shares: n, added, removed, updated}`.
Error codes: `not_in_team`, `team_ambiguous`, `not_admin`, `terms_unconfirmed`,
`not_token_account`, `shared_read_only`, `sync_locked`.

## Surfaces

| Surface | Change |
|---|---|
| Server | `0006_teams.sql`; `internal/teams/` (teams, members, invites, shares, keys, rows); `auth.go` reads `email`/`email_verified`; invite mail through SMTP; export covers teams |
| CLI | `haryx-core/src/team/` (API client, share encrypt/open, slot merge, key rotation); `usage_share` team scope; `haryx team create/invite/join/members/approve/remove/leave/share/unshare/rotate`; `list --json` gains `shared: {team, sharedBy}` |
| macOS app | Settings gains a **Team** pane (members, pending approvals with fingerprints, invite by email or link, your fingerprint); account card: **Share** action for token accounts, "Shared by …" badge, read-only fields on shared slots; terms warning sheet; Rotate prompt after remove |
| Windows app | the same pane, actions, badge, warning and prompt; same pane position as macOS |
| Web platform | Team page: members, invites, approvals, fingerprints; join link landing page. No token handling in the browser in this release |

## Tests

Server (`internal/teams`): every row of the permission table; caps; code invite expiry and use
count; email invite only for the verified matching email; email removed on accept/expiry; last
admin can't leave or be demoted; cascade on user delete; export includes teams.

Core (against `sync::remote::Memory`):
- share to one member: their slot appears, another member gets nothing;
- `all` share reaches a member approved later after an admin sync;
- unshare and remove drop the slot on every machine of the member; an active shared slot is
  switched off first;
- rotate replaces the token in place, keeping local alias/priority;
- a shared slot never appears in the member's `credential` rows;
- a share encrypted to another recipient fails closed (no slot, a logged warning);
- two members, one shared account: one fetch per due slot, a 429 parks both, the ledger cap holds;
- team key rotation on remove: the removed member can't open new team rows;
- browser-login share refused; setup-token share without risk acceptance refused.

Apps: `swift test` and `npm test` for the badge, read-only shared slot, and the Team pane states
(no sync set up, pending, admin, member).

## Phases

1. Server: migration, handlers, permission tests, email invite.
2. Core and CLI: recipients, team commands, shares, slot merge, revoke/rotate.
3. Core: team key and team-scoped `usage_share`.
4. macOS and Windows apps together; then the web Team page.
5. Docs: README, Privacy page, `roadmap.md`, CHANGELOG with the terms note.

Each phase lands with its tests; phases 2 and 3 ship in one release, so no release has shared
accounts without shared usage.

## Risks

- **Account suspension** under Anthropic's terms for shared Pro/Max tokens. Mitigation: explicit
  warning; nothing more is in HaryX's power.
- **Leaked token after removal.** Mitigation: Rotate, offered after every remove.
- **Server swapping recipients.** Mitigation: fingerprints in both apps, CLI and web.
- **`all` shares need an admin client online** to reach new members. Accepted; the member sees why.
- **Emails of non-users stored.** Mitigation: deleted on accept/expiry, Privacy and consent updated.
