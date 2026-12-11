package teams

import (
	"errors"
	"net/http"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/conghai20/haryx/server/api/internal/web"
)

const maxLabel = 8192 // characters, as team_share_labels_label_check

// Label is a share's label: age ciphertext to the team key of Epoch, of the account's email, org,
// alias, kind and sharer (docs/team-shares-web-plan.md). Never a token.
type Label struct {
	ShareID   string    `json:"shareId"`
	Label     string    `json:"label"`
	Epoch     int64     `json:"epoch"`
	Version   int64     `json:"version"`
	UpdatedAt time.Time `json:"updatedAt"`
}

// listLabels answers the labels the caller may see, by the rule of listShares: an admin every
// share's, a member those of the shares they hold. A label whose share has no row left is not one.
func (h *handler) listLabels(w http.ResponseWriter, r *http.Request, user, team string) {
	rows, _ := h.pool.Query(r.Context(), `select l.share_id::text, l.label, l.epoch, l.version, l.updated_at
		from team_share_labels l
		join team_members me on me.team_id = l.team_id and me.user_id = $2 and me.status = 'active'
		where l.team_id = $1 and exists (select 1 from team_shares s
			where s.team_id = l.team_id and s.share_id = l.share_id
			  and (me.role = 'admin' or s.member_id = $2))
		order by l.share_id`, team, user)
	list, err := pgx.CollectRows(rows, pgx.RowToStructByPos[Label])
	switch {
	case err != nil:
		web.InternalError(w, "list share labels", err)
	case len(list) > 0 || !denied(w, r, h.pool, team, user, false, "list share labels"):
		if list == nil {
			list = []Label{}
		}
		web.JSON(w, http.StatusOK, list)
	}
}

// putLabel writes a share's label: an admin, for a share that has a row, sealed to the team key
// of the current epoch (version_mismatch otherwise, as putKeys). A label that is there already
// takes the new one and the next version.
func (h *handler) putLabel(w http.ResponseWriter, r *http.Request, user, team string) {
	share, ok := pathID(r, "share")
	if !ok {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	var in struct {
		Label string
		Epoch int64
	}
	if !readJSON(w, r, &in) {
		return
	}
	if !isBase64(in.Label, maxLabel) {
		web.Error(w, http.StatusBadRequest, "invalid_label")
		return
	}
	// One statement: the team's epoch (no row at all when the caller is no admin) and the label
	// written, or an empty shareId when the epoch is not the current one or the share has no row.
	var current int64
	var out Label
	err := h.pool.QueryRow(r.Context(), `with t as (select epoch from teams where team_id = $1 and `+adminCaller+` for share),
		put as (
			insert into team_share_labels (team_id, share_id, epoch, label)
			select $1, $3, $4, $5 from t
			where t.epoch = $4 and $4 >= 1
			  and exists (select 1 from team_shares where team_id = $1 and share_id = $3)
			on conflict (team_id, share_id) do update
				set epoch = excluded.epoch, label = excluded.label,
					version = team_share_labels.version + 1, updated_at = now()
			returning share_id::text, label, epoch, version, updated_at)
		select t.epoch, coalesce(put.share_id, ''), coalesce(put.label, ''), coalesce(put.epoch, 0),
			coalesce(put.version, 0), coalesce(put.updated_at, now())
		from t left join put on true`, team, user, share, in.Epoch, in.Label).
		Scan(&current, &out.ShareID, &out.Label, &out.Epoch, &out.Version, &out.UpdatedAt)
	switch {
	case errors.Is(err, pgx.ErrNoRows):
		if !denied(w, r, h.pool, team, user, true, "put share label") {
			web.Error(w, http.StatusNotFound, "not_member")
		}
	case err != nil:
		web.InternalError(w, "put share label", err)
	case out.ShareID != "":
		web.JSON(w, http.StatusOK, out)
	case current != in.Epoch || in.Epoch < 1:
		web.Error(w, http.StatusPreconditionFailed, "version_mismatch")
	default:
		web.Error(w, http.StatusNotFound, "not_found") // the share has no row
	}
}
