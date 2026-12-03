package teams

import (
	"context"
	"errors"
	"net/http"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/web"
)

// Summary is one of the caller's teams in GET /teams.
type Summary struct {
	TeamID      string `json:"teamId"`
	Name        string `json:"name"`
	Role        string `json:"role"`
	Status      string `json:"status"`
	Epoch       int64  `json:"epoch"`
	MemberCount int    `json:"memberCount"`
}

// OpenInvite is an email invite addressed to the caller's verified email. The email itself is
// not repeated.
type OpenInvite struct {
	InviteID  string    `json:"inviteId"`
	TeamID    string    `json:"teamId"`
	TeamName  string    `json:"teamName"`
	InvitedBy string    `json:"invitedBy"`
	ExpiresAt time.Time `json:"expiresAt"`
}

// List is GET /teams.
type List struct {
	Teams   []Summary    `json:"teams"`
	Invites []OpenInvite `json:"invites"`
}

// Member is one member of a team as its active members see it.
type Member struct {
	UserID      string    `json:"userId"`
	Label       string    `json:"label"`
	Role        string    `json:"role"`
	Status      string    `json:"status"`
	Recipient   *string   `json:"recipient"`
	Fingerprint *string   `json:"fingerprint"`
	JoinedAt    time.Time `json:"joinedAt"`
	HasKey      bool      `json:"hasKey"` // holds the team key of the current epoch
}

// Invite is an open invite as the team's admins see it: the code is never listed again.
type Invite struct {
	InviteID  string    `json:"inviteId"`
	Email     *string   `json:"email"`
	ExpiresAt time.Time `json:"expiresAt"`
	MaxUses   int       `json:"maxUses"`
	Uses      int       `json:"uses"`
}

// Detail is GET /teams/{team}. Invites are listed to admins only.
type Detail struct {
	TeamID  string   `json:"teamId"`
	Name    string   `json:"name"`
	Epoch   int64    `json:"epoch"`
	Role    string   `json:"role"`
	Members []Member `json:"members"`
	Invites []Invite `json:"invites,omitempty"`
}

// Teams are the user's memberships, pending ones included.
func Teams(ctx context.Context, q querier, user string) ([]Summary, error) {
	rows, _ := q.Query(ctx, `select t.team_id::text, t.name, m.role, m.status, t.epoch,
			(select count(*) from team_members c where c.team_id = t.team_id)::int
		from team_members m join teams t using (team_id)
		where m.user_id = $1 order by t.name, t.team_id`, user)
	return pgx.CollectRows(rows, pgx.RowToStructByPos[Summary])
}

// openInvites are the email invites the caller can accept: addressed to their verified email,
// open, and of a team they are not in.
func openInvites(ctx context.Context, q querier, user auth.User) ([]OpenInvite, error) {
	if !user.EmailVerified || user.Email == "" {
		return []OpenInvite{}, nil
	}
	rows, _ := q.Query(ctx, `select i.invite_id::text, i.team_id::text, t.name, i.invited_by, i.expires_at
		from team_invites i join teams t using (team_id)
		where lower(i.email) = lower($1) and i.expires_at > now() and i.uses < i.max_uses
			and not exists (select 1 from team_members m where m.team_id = i.team_id and m.user_id = $2)
		order by i.expires_at, i.invite_id`, user.Email, user.ID)
	return pgx.CollectRows(rows, pgx.RowToStructByPos[OpenInvite])
}

func (h *handler) list(w http.ResponseWriter, r *http.Request, user auth.User) {
	var out List
	opts := pgx.TxOptions{IsoLevel: pgx.RepeatableRead, AccessMode: pgx.ReadOnly}
	err := pgx.BeginTxFunc(r.Context(), h.pool, opts, func(tx pgx.Tx) error {
		var err error
		if out.Teams, err = Teams(r.Context(), tx, user.ID); err != nil {
			return err
		}
		out.Invites, err = openInvites(r.Context(), tx, user)
		return err
	})
	if err != nil {
		web.InternalError(w, "list teams", err)
		return
	}
	web.JSON(w, http.StatusOK, out)
}

// create makes a team with the caller as its active admin.
func (h *handler) create(w http.ResponseWriter, r *http.Request, user auth.User) {
	var in struct{ Name, Label string }
	if !readJSON(w, r, &in) {
		return
	}
	name, ok := cleanName(in.Name)
	if !ok {
		web.Error(w, http.StatusBadRequest, "invalid_name")
		return
	}
	label, ok := cleanName(in.Label)
	if !ok {
		web.Error(w, http.StatusBadRequest, "invalid_label")
		return
	}
	var out Detail
	err := pgx.BeginFunc(r.Context(), h.pool, func(tx pgx.Tx) error {
		var team string
		if err := tx.QueryRow(r.Context(), `insert into teams (name, created_by) values ($1, $2)
			returning team_id::text`, name, user.ID).Scan(&team); err != nil {
			return err
		}
		if _, err := tx.Exec(r.Context(), `insert into team_members (team_id, user_id, role, label, status)
			values ($1, $2, 'admin', $3, 'active')`, team, user.ID, label); err != nil {
			return err
		}
		var err error
		out, err = detail(r.Context(), tx, team, user.ID)
		return err
	})
	switch _, constraint := pgCode(err); {
	case err == nil:
		web.JSON(w, http.StatusCreated, out)
	case constraint == "team_members_limit":
		web.Error(w, http.StatusUnprocessableEntity, "limit")
	default:
		web.InternalError(w, "create team", err)
	}
}

// errNotMember is detail's answer for a caller who is not an active member of the team.
var errNotMember = errors.New("not an active member")

// detail reads the team as the caller sees it. Each query carries the membership check.
func detail(ctx context.Context, q querier, team, user string) (Detail, error) {
	out := Detail{Members: []Member{}}
	err := q.QueryRow(ctx, `select t.team_id::text, t.name, t.epoch, m.role
		from teams t join team_members m on m.team_id = t.team_id
		where t.team_id = $1 and m.user_id = $2 and m.status = 'active'`, team, user).
		Scan(&out.TeamID, &out.Name, &out.Epoch, &out.Role)
	if errors.Is(err, pgx.ErrNoRows) {
		return out, errNotMember
	}
	if err != nil {
		return out, err
	}
	rows, _ := q.Query(ctx, `select m.user_id::text, m.label, m.role, m.status, r.recipient, r.fingerprint,
			m.joined_at, exists (select 1 from team_keys k join teams t on t.team_id = k.team_id
				where k.team_id = m.team_id and k.user_id = m.user_id and k.epoch = t.epoch)
		from team_members m left join user_recipients r on r.user_id = m.user_id
		where m.team_id = $1 and `+activeCaller+`
		order by m.joined_at, m.user_id`, team, user)
	if out.Members, err = pgx.CollectRows(rows, pgx.RowToStructByPos[Member]); err != nil {
		return out, err
	}
	if out.Role != "admin" {
		return out, nil
	}
	rows, _ = q.Query(ctx, `select invite_id::text, email, expires_at, max_uses, uses
		from team_invites
		where team_id = $1 and expires_at > now() and uses < max_uses and `+adminCaller+`
		order by created_at, invite_id`, team, user)
	out.Invites, err = pgx.CollectRows(rows, pgx.RowToStructByPos[Invite])
	if err == nil && out.Invites == nil {
		out.Invites = []Invite{}
	}
	return out, err
}

func (h *handler) show(w http.ResponseWriter, r *http.Request, user, team string) {
	var out Detail
	opts := pgx.TxOptions{IsoLevel: pgx.RepeatableRead, AccessMode: pgx.ReadOnly}
	err := pgx.BeginTxFunc(r.Context(), h.pool, opts, func(tx pgx.Tx) error {
		var err error
		out, err = detail(r.Context(), tx, team, user)
		return err
	})
	switch {
	case err == nil:
		web.JSON(w, http.StatusOK, out)
	case errors.Is(err, errNotMember):
		web.Error(w, http.StatusNotFound, "not_member")
	default:
		web.InternalError(w, "show team", err)
	}
}

func (h *handler) rename(w http.ResponseWriter, r *http.Request, user, team string) {
	var in struct{ Name string }
	if !readJSON(w, r, &in) {
		return
	}
	name, ok := cleanName(in.Name)
	if !ok {
		web.Error(w, http.StatusBadRequest, "invalid_name")
		return
	}
	tag, err := h.pool.Exec(r.Context(), `update teams set name = $3
		where team_id = $1 and `+adminCaller, team, user, name)
	h.done(w, r, tag.RowsAffected(), err, team, user, "rename team")
}

// deleteTeam deletes the team and, by cascade, its members, invites, keys, shares and rows.
func (h *handler) deleteTeam(w http.ResponseWriter, r *http.Request, user, team string) {
	tag, err := h.pool.Exec(r.Context(), `delete from teams where team_id = $1 and `+adminCaller, team, user)
	h.done(w, r, tag.RowsAffected(), err, team, user, "delete team")
}

// done answers 204 for an admin statement that touched a row, and the reason when it did not.
func (h *handler) done(w http.ResponseWriter, r *http.Request, n int64, err error, team, user, what string) {
	switch {
	case err != nil:
		web.InternalError(w, what, err)
	case n > 0:
		noContent(w)
	case !denied(w, r, h.pool, team, user, true, what):
		web.Error(w, http.StatusNotFound, "not_found")
	}
}
