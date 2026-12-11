package teams

import (
	"context"
	"errors"
	"net/http"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/conghai20/haryx/server/api/internal/web"
)

const (
	maxShareBody = 65536 // characters, as team_shares_body_check
	maxWrapped   = 8192  // characters, as team_keys_wrapped_check
)

// Share is one member's row of a shared account. Body is present only on the caller's own rows.
type Share struct {
	ShareID   string    `json:"shareId"`
	MemberID  string    `json:"memberId"`
	Scope     string    `json:"scope"`
	Version   int64     `json:"version"`
	UpdatedAt time.Time `json:"updatedAt"`
	Body      *string   `json:"body,omitempty"`
}

const shareColumns = `share_id::text, member_id::text, scope, version, updated_at`

// Shares are a team's share rows as user sees them: an admin every row, a member their own; the
// body only on their own. A user who is not an active member sees none.
func Shares(ctx context.Context, q querier, team, user string) ([]Share, error) {
	rows, _ := q.Query(ctx, `select s.share_id::text, s.member_id::text, s.scope, s.version, s.updated_at,
			case when s.member_id = $2 then s.body end
		from team_shares s
		join team_members me on me.team_id = s.team_id and me.user_id = $2 and me.status = 'active'
		where s.team_id = $1 and (me.role = 'admin' or s.member_id = $2)
		order by s.share_id, s.member_id`, team, user)
	return pgx.CollectRows(rows, pgx.RowToStructByPos[Share])
}

func (h *handler) listShares(w http.ResponseWriter, r *http.Request, user, team string) {
	list, err := Shares(r.Context(), h.pool, team, user)
	switch {
	case err != nil:
		web.InternalError(w, "list shares", err)
	case len(list) > 0 || !denied(w, r, h.pool, team, user, false, "list shares"):
		if list == nil {
			list = []Share{}
		}
		web.JSON(w, http.StatusOK, list)
	}
}

// putShare writes one member's row of a share: an admin, to an active member. A row that is
// there already takes the new scope and body and the next version.
func (h *handler) putShare(w http.ResponseWriter, r *http.Request, user, team string) {
	share, ok1 := pathID(r, "share")
	member, ok2 := pathID(r, "member")
	if !ok1 || !ok2 {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	var in struct{ Scope, Body string }
	if !readJSON(w, r, &in) {
		return
	}
	if in.Scope != "all" && in.Scope != "members" {
		web.Error(w, http.StatusBadRequest, "invalid_scope")
		return
	}
	if !isBase64(in.Body, maxShareBody) {
		web.Error(w, http.StatusBadRequest, "invalid_body")
		return
	}
	var out Share
	err := h.pool.QueryRow(r.Context(), `insert into team_shares (team_id, share_id, member_id, scope, body)
		select $1, $3, $4, $5, $6
		where `+adminCaller+` and exists (select 1 from team_members
			where team_id = $1 and user_id = $4 and status = 'active')
		on conflict (team_id, share_id, member_id) do update
			set scope = excluded.scope, body = excluded.body,
				version = team_shares.version + 1, updated_at = now()
		returning `+shareColumns+`, body`, team, user, share, member, in.Scope, in.Body).
		Scan(&out.ShareID, &out.MemberID, &out.Scope, &out.Version, &out.UpdatedAt, &out.Body)
	switch _, constraint := pgCode(err); {
	case err == nil:
		web.JSON(w, http.StatusOK, out)
	case constraint == "team_shares_limit":
		web.Error(w, http.StatusUnprocessableEntity, "share_limit")
	case !errors.Is(err, pgx.ErrNoRows):
		web.InternalError(w, "put share", err)
	case !denied(w, r, h.pool, team, user, true, "put share"):
		web.Error(w, http.StatusUnprocessableEntity, "not_member") // the target is not an active member
	}
}

// deleteShare deletes every member's row of a share, and with the last one its label
// (team_share_labels_orphan, in the same statement). Idempotent.
func (h *handler) deleteShare(w http.ResponseWriter, r *http.Request, user, team string) {
	share, ok := pathID(r, "share")
	if !ok {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	tag, err := h.pool.Exec(r.Context(), `delete from team_shares
		where team_id = $1 and share_id = $3 and `+adminCaller, team, user, share)
	h.idempotent(w, r, tag.RowsAffected(), err, team, user, true, "delete share")
}

// deleteShareRow deletes one member's row of a share. Idempotent.
func (h *handler) deleteShareRow(w http.ResponseWriter, r *http.Request, user, team string) {
	share, ok1 := pathID(r, "share")
	member, ok2 := pathID(r, "member")
	if !ok1 || !ok2 {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	tag, err := h.pool.Exec(r.Context(), `delete from team_shares
		where team_id = $1 and share_id = $3 and member_id = $4 and `+adminCaller, team, user, share, member)
	h.idempotent(w, r, tag.RowsAffected(), err, team, user, true, "delete share row")
}

// idempotent answers 204 for a delete, also when there was nothing to delete, unless the caller
// lacks the access.
func (h *handler) idempotent(w http.ResponseWriter, r *http.Request, n int64, err error, team, user string, admin bool, what string) {
	switch {
	case err != nil:
		web.InternalError(w, what, err)
	case n > 0 || !denied(w, r, h.pool, team, user, admin, what):
		noContent(w)
	}
}

// Key is the caller's wrap of the team key.
type Key struct {
	Epoch   int64  `json:"epoch"`
	Wrapped string `json:"wrapped"`
}

func (h *handler) myKey(w http.ResponseWriter, r *http.Request, user, team string) {
	var out Key
	err := h.pool.QueryRow(r.Context(), `select k.epoch, k.wrapped
		from team_keys k join teams t on t.team_id = k.team_id
		where k.team_id = $1 and k.user_id = $2 and k.epoch = t.epoch and `+activeCaller,
		team, user).Scan(&out.Epoch, &out.Wrapped)
	switch {
	case err == nil:
		web.JSON(w, http.StatusOK, out)
	case !errors.Is(err, pgx.ErrNoRows):
		web.InternalError(w, "team key", err)
	case !denied(w, r, h.pool, team, user, false, "team key"):
		web.Error(w, http.StatusNotFound, "no_key")
	}
}

// errKeys carries a refused key publish out of the transaction.
type errKeys struct {
	status int
	code   string
}

func (e errKeys) Error() string { return e.code }

// putKeys publishes wraps of the team key. epoch = current+1 rotates: older keys and every team
// row go, and the team moves to the new epoch. epoch = current (once there is one) adds or
// replaces wraps. Every wrap is for an active member, or nothing changes (not_member).
func (h *handler) putKeys(w http.ResponseWriter, r *http.Request, user, team string) {
	var in struct {
		Epoch   int64
		Wrapped map[string]string
	}
	if !readJSON(w, r, &in) {
		return
	}
	if len(in.Wrapped) == 0 || len(in.Wrapped) > maxMembers {
		web.Error(w, http.StatusBadRequest, "invalid_wrapped")
		return
	}
	users := make([]string, 0, len(in.Wrapped))
	bodies := make([]string, 0, len(in.Wrapped))
	seen := map[string]bool{}
	for id, body := range in.Wrapped {
		id = strings.ToLower(id)
		if !uuidRE.MatchString(id) || seen[id] || !isBase64(body, maxWrapped) {
			web.Error(w, http.StatusBadRequest, "invalid_wrapped")
			return
		}
		seen[id] = true
		users, bodies = append(users, id), append(bodies, body)
	}
	allowed := true
	err := pgx.BeginFunc(r.Context(), h.pool, func(tx pgx.Tx) error {
		var current int64
		err := tx.QueryRow(r.Context(), `select epoch from teams
			where team_id = $1 and `+adminCaller+` for no key update`, team, user).Scan(&current)
		if errors.Is(err, pgx.ErrNoRows) {
			allowed = false
			return nil
		}
		if err != nil {
			return err
		}
		return writeKeys(r.Context(), tx, team, user, current, in.Epoch, users, bodies)
	})
	var refused errKeys
	switch {
	case errors.As(err, &refused):
		web.Error(w, refused.status, refused.code)
	case err != nil:
		web.InternalError(w, "put team keys", err)
	case !allowed:
		if !denied(w, r, h.pool, team, user, true, "put team keys") {
			web.Error(w, http.StatusNotFound, "not_member")
		}
	default:
		noContent(w)
	}
}

func writeKeys(ctx context.Context, tx pgx.Tx, team, user string, current, epoch int64, users, bodies []string) error {
	switch {
	case epoch == current+1:
		if _, err := tx.Exec(ctx, `delete from team_keys where team_id = $1`, team); err != nil {
			return err
		}
		if _, err := tx.Exec(ctx, `delete from team_rows where team_id = $1`, team); err != nil {
			return err
		}
		// Labels are sealed to the old key too; admins' next sync seals them to the new one.
		if _, err := tx.Exec(ctx, `delete from team_share_labels where team_id = $1`, team); err != nil {
			return err
		}
		if _, err := tx.Exec(ctx, `update teams set epoch = $2 where team_id = $1`, team, epoch); err != nil {
			return err
		}
	case epoch == current && current >= 1:
	default:
		return errKeys{http.StatusPreconditionFailed, "version_mismatch"}
	}
	var active int
	if err := tx.QueryRow(ctx, `select count(*) from team_members
		where team_id = $1 and status = 'active' and user_id = any($2::uuid[])`, team, users).Scan(&active); err != nil {
		return err
	}
	if active != len(users) {
		return errKeys{http.StatusUnprocessableEntity, "not_member"}
	}
	_, err := tx.Exec(ctx, `insert into team_keys (team_id, user_id, epoch, wrapped)
		select $1, u, $3, b from unnest($4::uuid[], $5::text[]) as w (u, b)
		where `+adminCaller+`
		on conflict (team_id, user_id) do update set epoch = excluded.epoch, wrapped = excluded.wrapped`,
		team, user, epoch, users, bodies)
	return err
}
