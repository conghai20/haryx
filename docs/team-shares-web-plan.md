# Plan: shared accounts on the web Team page

Status: proposed, waiting for approval. Follows `docs/team-share-plan.md` ("Contract").

## Problem

The web Team page lists people and fingerprints but never the accounts the team shares. A member
can't see what they were given; an admin can't check who holds what before removing someone. The
macOS and Windows apps show this list because the admin's machine knows each account it shared.
The web knows nothing it can read:

- `GET /teams/{team}/shares` gives share ids, member ids, scope and version, with no name.
- A member's own rows carry `body`, but the body holds the **token**. The contract keeps share
  bodies off the web, and opening one there to read its email would put a token in a browser tab.

## Proposal: a share label sealed to the team key

Add one field per share, readable by every active member and never by the server:

- **`team_share_labels(team_id, share_id, label, version, updated_at)`**. `label` is base64 age
  ciphertext to the current **team key's** recipient (section 5 of the contract), of
  `{"v":1,"shareId","kind":"setup-token"|"api-key","email","org","alias","sharedBy"}`. No token.
- **Written by admin clients** (CLI, macOS, Windows) whenever they write a share's rows (share,
  rotate, scope change), and re-sealed to the new key when the team key rotates (they already
  re-encrypt `team_rows` then).
- **Read by the web**: after the user unlocks sync, `GET /teams/{team}/keys/me` gives the wrapped
  team key; the sync key (`SyncKey.decrypter`) opens it, and the team key opens the labels.
  The web holds the team key in memory only, like the sync key, and drops it on lock.

### HTTP

| Method and path | Who | Body / answer |
|---|---|---|
| `GET /teams/{team}/share-labels` | active member | `[{shareId,label,version,updatedAt}]` |
| `PUT /teams/{team}/share-labels/{share}` | admin | `{label}` → row; upsert |
| `DELETE /teams/{team}/shares/{share}` | admin | also deletes the label (cascade) |
| `PUT /teams/{team}/keys` with a new epoch | admin | also deletes every label (they are sealed to the old key) |

## The three surfaces and the server

- **Server** (`server/api/internal/teams`): migration `0007_team_share_labels.sql`, the routes
  above, cascade on share delete, label wipe on a new epoch, tests beside `shares.go`.
- **CLI / core** (`cli/crates/haryx-core` team module): write the label with every share write and
  on rotate; `haryx team` lists labels it can open. Older CLIs ignore the table, so a label can be
  missing: every reader must handle "no label".
- **macOS and Windows**: nothing new to show (they already list shares from local data); their
  share actions go through the CLI or core, which writes the label.
- **Web** (`apps/platform`):
  - A "Shared accounts" list in `TeamPanel`: account (alias, else email), kind, and holders
    ("Everyone" or names).
  - With sync locked, one line saying to unlock to see the names.
  - A share with no label reads "An account shared before this version".
  - Remove-member and leave dialogs name the accounts that will go.

## Tasks

1. Server: migration, routes, tests. `[independent]`
2. Core and CLI: seal and write labels on share, rotate and scope change; read in `haryx team`.
   `[depends: 1]`
3. Web: unwrap the team key, open labels, render the list and the dialog wording. `[depends: 1]`
4. Backfill: on the next sync, an admin client writes labels for shares that have none.
   `[depends: 2]`
5. Docs: contract table in `team-share-plan.md`, CHANGELOG, user guide. `[depends: 2, 3]`

Verification: `go test ./...` in `server/api`, `cargo test`, `npm test` in `apps/platform`, and a
browser check of the list at 390 and 1440 with a locked and an unlocked vault.

## Risks

- **Metadata exposure.** Labels hold emails and org names. They are sealed to the team key, so
  the server still sees only ciphertext; a removed member keeps any labels they already read
  (as with any synced data).
- **Missing labels.** Until an admin client with this version runs, labels don't exist. The web
  shows a neutral row rather than nothing.
- **Key rotation races.** A label sealed to an old epoch is dropped on read, the same rule as
  `team_rows`.

## Out of scope

- Showing or using tokens on the web.
- Sharing, unsharing or rotating from the web.
