package teams

import (
	"context"
	"errors"
	"time"

	"github.com/jackc/pgx/v5"
)

// Membership is one of the user's teams with their place in it, for the export.
type Membership struct {
	TeamID   string    `json:"teamId"`
	Name     string    `json:"name"`
	Role     string    `json:"role"`
	Label    string    `json:"label"`
	Status   string    `json:"status"`
	JoinedAt time.Time `json:"joinedAt"`
}

// HeldShare is a share row addressed to the user, for the export: ciphertext to their key.
type HeldShare struct {
	TeamID    string    `json:"teamId"`
	ShareID   string    `json:"shareId"`
	Scope     string    `json:"scope"`
	Body      string    `json:"body"`
	Version   int64     `json:"version"`
	UpdatedAt time.Time `json:"updatedAt"`
}

// HeldKey is the user's wrap of a team key, for the export.
type HeldKey struct {
	TeamID  string `json:"teamId"`
	Epoch   int64  `json:"epoch"`
	Wrapped string `json:"wrapped"`
}

// Held is what team share holds about the user: their recipient (nil when none), memberships,
// and the shares and team keys addressed to them.
type Held struct {
	Recipient  *Recipient
	Teams      []Membership
	TeamShares []HeldShare
	TeamKeys   []HeldKey
}

// ReadHeld reads Held for the export.
func ReadHeld(ctx context.Context, q querier, user string) (Held, error) {
	var out Held
	var rec Recipient
	err := q.QueryRow(ctx, `select recipient, fingerprint from user_recipients where user_id = $1`, user).
		Scan(&rec.Recipient, &rec.Fingerprint)
	switch {
	case err == nil:
		out.Recipient = &rec
	case !errors.Is(err, pgx.ErrNoRows):
		return out, err
	}
	rows, _ := q.Query(ctx, `select t.team_id::text, t.name, m.role, m.label, m.status, m.joined_at
		from team_members m join teams t using (team_id)
		where m.user_id = $1 order by m.joined_at, t.team_id`, user)
	if out.Teams, err = pgx.CollectRows(rows, pgx.RowToStructByPos[Membership]); err != nil {
		return out, err
	}
	rows, _ = q.Query(ctx, `select team_id::text, share_id::text, scope, body, version, updated_at
		from team_shares where member_id = $1 order by team_id, share_id`, user)
	if out.TeamShares, err = pgx.CollectRows(rows, pgx.RowToStructByPos[HeldShare]); err != nil {
		return out, err
	}
	rows, _ = q.Query(ctx, `select team_id::text, epoch, wrapped from team_keys
		where user_id = $1 order by team_id`, user)
	out.TeamKeys, err = pgx.CollectRows(rows, pgx.RowToStructByPos[HeldKey])
	return out, err
}
