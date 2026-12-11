# Plan: shared accounts on the web Team page

Status: built (unreleased; see `CHANGELOG.md`). Follows `docs/team-share-plan.md` ("Contract").

## Problem

The web Team page listed people and fingerprints but never the accounts the team shares. A member
couldn't see what they were given; an admin couldn't check who holds what before removing someone.
The macOS and Windows apps show this list because the admin's machine knows each account it
shared. The web knew nothing it could read:

- `GET /teams/{team}/shares` gives share ids, member ids, scope and version, with no name.
- A member's own rows carry `body`, but the body holds the **token**. The contract keeps share
  bodies off the web, and opening one there to read its email would put a token in a browser tab.

## Design: a share label sealed to the team key

One field per share, readable by every active member and never by the server:

- **`team_share_labels(team_id, share_id, epoch, label, version, updated_at)`**
  (`server/api/internal/db/migrations/0008_team_share_labels.sql`). `label` is base64 age
  ciphertext to the **team key** of `epoch` (section 5 of the contract), of
  `{"v":1,"shareId","kind":"setup-token"|"api-key","email","org","alias","sharedBy"}`. No token,
  and no holders list.
- **Written by admin clients** (CLI, and the macOS and Windows apps through it) wherever share rows
  are written: `write_rows` in `cli/crates/haryx-core/src/team/shares.rs`, which every share,
  rotate, scope change and fan-out goes through. Nothing re-encrypts on a key rotation (the new
  epoch is a fresh key and the server wipes `team_rows`), so re-sealing is new: on every sync an
  admin labels each share it holds a copy of whose label is missing or sealed to an older epoch
  (`shares::label_missing`). That one step covers re-sealing after a rotation and the backfill of
  shares from before labels. `team remove` runs it right after its rotation. An admin can only
  label shares it holds a copy of; others wait for their owner admin.
- **Read by the web**: after the user unlocks sync, `GET /teams/{team}/keys/me` gives the wrapped
  team key; the sync key opens it, and the team key opens the labels. The team key is used for that
  load only and never kept; the opened names are dropped when sync locks.
- **Visibility** (owner's decision): admins see every shared account and its holders; a member
  sees only the shares they hold, the rule of `GET /teams/{team}/shares`.

### HTTP

| Method and path | Who | Body / answer |
|---|---|---|
| `GET /teams/{team}/share-labels` | active member | `[{shareId,label,epoch,version,updatedAt}]`: admins every label, members those of shares they hold; only labels whose share still has a row |
| `PUT /teams/{team}/share-labels/{share}` | admin | `{label,epoch}` → the label; upsert. `version_mismatch` (412) unless `epoch` is the team's current one, `not_found` if the share has no row |
| `DELETE /teams/{team}/shares/{share}` | admin | also deletes the label |
| `PUT /teams/{team}/keys` with a new epoch | admin | also deletes every label (they are sealed to the old key) |

`team_shares` has no parent row per share, so no foreign key can cascade from a share to its
label. A trigger (`team_share_labels_orphan`) deletes the label in the same statement that removes
the share's last row, which covers unshare, a removed or leaving member, and a replaced recipient.
The team's labels go with the team. Labels are written only for a share with a row, so a team holds
at most as many labels as shares (100) and needs no cap of its own.

## The three surfaces and the server

- **Server** (`server/api/internal/teams/labels.go`): the migration, the routes, the trigger, the
  wipe on a new epoch, tests in `labels_test.go` and `teams_test.go` (`TestPermissions`).
- **CLI / core**: labels written on every share write and by `label_missing` on an admin's sync and
  after `team remove`. A server from before labels answers 404 and is skipped. `haryx team show`
  now lists a member's shares too (from their own copies, which the CLI may open; `members` is just
  them). Older CLIs ignore the table, so a label can be missing: every reader handles "no label".
- **macOS and Windows**: nothing new to show; their share actions go through the CLI, which writes
  the label. With `team show` listing a member's shares, both apps keep Unshare and Rotate admin
  only; the macOS footer explaining them is now admin only too, as on Windows.
- **Web** (`apps/platform`): a "Shared accounts" list in `TeamPanel`: account (alias, else email),
  kind, and holders ("Everyone" or names) for admins, "Shared with you by …" for members. With sync
  locked, one line saying to unlock to see the names. A share with no label reads "An account
  shared before this version". The remove-member and leave dialogs name the accounts that go.

## Tasks

1. Server: migration, routes, tests. Done.
2. Core and CLI: seal and write labels on share, rotate and scope change; `team show` for members.
   Done.
3. Web: unwrap the team key, open labels, render the list and the dialog wording. Done.
4. Backfill: on every sync an admin client writes labels that are missing or stale. Done (task 2).
5. Docs: contract table in `team-share-plan.md`, CHANGELOG, user guide. Done.

Verification: `server/api/test.sh`, `cargo test`, `npm test` in `apps/platform`, a fixture sealed
by Rust (`haryx-core/tests/team_label_fixture.rs`) that the web test opens, and a browser check of
the list at 390 and 1440 with a locked and an unlocked vault.

## Risks

- **Metadata exposure.** Labels hold emails and org names. They are sealed to the team key, so
  the server still sees only ciphertext; a removed member keeps any labels they already read
  (as with any synced data).
- **Removing a member on the web does not rotate the team key.** The web's remove-member
  (`TeamPanel.svelte`, `DELETE /members/{user}`) deletes the member's shares and key wrap but, unlike
  the CLI (`team::remove_member`), does not make a new epoch: the web never holds a way to wrap a
  new key for everyone. A removed member who kept the team key could read labels (and team usage
  rows) written later, until an admin's app rotates. Not fixed by this change.
- **Missing labels.** Until an admin client with this version syncs, labels don't exist. The web
  shows a neutral row rather than nothing.
- **Key rotation races.** A label sealed to an old epoch is refused on write (`version_mismatch`)
  and dropped on read, the same rule as `team_rows`; the admin's next sync seals it again.

## Out of scope

- Showing or using tokens on the web.
- Sharing, unsharing or rotating from the web.
