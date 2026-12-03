package teams

import (
	"context"
	"errors"
	"net/http"

	"github.com/jackc/pgx/v5"

	"github.com/conghai20/haryx/server/api/internal/web"
)

// approve makes a pending member active. Approving an active member again changes nothing.
func (h *handler) approve(w http.ResponseWriter, r *http.Request, user, team string) {
	target, ok := pathID(r, "user")
	if !ok {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	var status string
	err := h.pool.QueryRow(r.Context(), `with t as (
			select status from team_members where team_id = $1 and user_id = $3 and `+adminCaller+`
		), u as (
			update team_members set status = 'active'
			where team_id = $1 and user_id = $3 and status = 'pending' and `+adminCaller+`
		)
		select status from t`, team, user, target).Scan(&status)
	switch {
	case err == nil:
		noContent(w)
	case !errors.Is(err, pgx.ErrNoRows):
		web.InternalError(w, "approve member", err)
	case !denied(w, r, h.pool, team, user, true, "approve member"):
		web.Error(w, http.StatusNotFound, "not_found")
	}
}

// errLastAdmin refuses a change that would leave the team with no active admin.
var errLastAdmin = errors.New("last_admin")

// lockTeam locks the team's row for a membership change by an admin, so two admins demoting or
// removing each other at once are taken one after the other. It reports whether the caller is an
// active admin (or, with self, the target themself: leaving needs no role).
func lockTeam(ctx context.Context, tx pgx.Tx, team, user, target string, self bool) (bool, error) {
	var ok bool
	err := tx.QueryRow(ctx, `select `+adminCaller+` or ($4 and exists (select 1 from team_members
			where team_id = $1 and user_id = $2 and $2 = $3))
		from teams where team_id = $1 for no key update`, team, user, target, self).Scan(&ok)
	if errors.Is(err, pgx.ErrNoRows) {
		return false, nil
	}
	return ok, err
}

// soleAdmin reports whether target is the team's only active admin.
func soleAdmin(ctx context.Context, tx pgx.Tx, team, target string) (bool, error) {
	var sole bool
	err := tx.QueryRow(ctx, `select coalesce(bool_and(user_id = $2), false)
		from team_members where team_id = $1 and role = 'admin' and status = 'active'`,
		team, target).Scan(&sole)
	return sole, err
}

// setRole promotes or demotes an active member. Demoting the last admin is last_admin.
func (h *handler) setRole(w http.ResponseWriter, r *http.Request, user, team string) {
	target, ok := pathID(r, "user")
	if !ok {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	var in struct{ Role string }
	if !readJSON(w, r, &in) {
		return
	}
	if in.Role != "admin" && in.Role != "member" {
		web.Error(w, http.StatusBadRequest, "invalid_role")
		return
	}
	var n int64
	allowed := true
	err := pgx.BeginFunc(r.Context(), h.pool, func(tx pgx.Tx) error {
		var err error
		if allowed, err = lockTeam(r.Context(), tx, team, user, target, false); err != nil || !allowed {
			return err
		}
		if in.Role == "member" {
			sole, err := soleAdmin(r.Context(), tx, team, target)
			if err != nil {
				return err
			}
			if sole {
				return errLastAdmin
			}
		}
		tag, err := tx.Exec(r.Context(), `update team_members set role = $4
			where team_id = $1 and user_id = $3 and status = 'active' and `+adminCaller,
			team, user, target, in.Role)
		n = tag.RowsAffected()
		return err
	})
	h.memberChange(w, r, err, allowed, n, team, user, "set member role")
}

// removeMember removes a member (an admin), or the caller leaves (any member, pending ones too).
// Their shares and team key go with them (foreign keys). The last admin cannot go: last_admin.
func (h *handler) removeMember(w http.ResponseWriter, r *http.Request, user, team string) {
	target, ok := pathID(r, "user")
	if !ok {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	var n int64
	allowed := true
	err := pgx.BeginFunc(r.Context(), h.pool, func(tx pgx.Tx) error {
		var err error
		if allowed, err = lockTeam(r.Context(), tx, team, user, target, true); err != nil || !allowed {
			return err
		}
		sole, err := soleAdmin(r.Context(), tx, team, target)
		if err != nil {
			return err
		}
		if sole {
			return errLastAdmin
		}
		tag, err := tx.Exec(r.Context(), `delete from team_members
			where team_id = $1 and user_id = $3 and ($2 = $3 or `+adminCaller+`)`, team, user, target)
		n = tag.RowsAffected()
		return err
	})
	h.memberChange(w, r, err, allowed, n, team, user, "remove member")
}

// memberChange answers a setRole or removeMember transaction.
func (h *handler) memberChange(w http.ResponseWriter, r *http.Request, err error, allowed bool, n int64, team, user, what string) {
	switch {
	case errors.Is(err, errLastAdmin):
		web.Error(w, http.StatusConflict, "last_admin")
	case err != nil:
		web.InternalError(w, what, err)
	case !allowed:
		if !denied(w, r, h.pool, team, user, true, what) {
			web.Error(w, http.StatusNotFound, "not_found")
		}
	case n == 0:
		web.Error(w, http.StatusNotFound, "not_found")
	default:
		noContent(w)
	}
}
