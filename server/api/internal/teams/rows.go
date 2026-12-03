package teams

import (
	"errors"
	"net/http"
	"regexp"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/jackc/pgx/v5"

	"github.com/conghai20/haryx/server/api/internal/web"
)

// Team rows follow /sync/rows (internal/sync): the same shape, CAS and errors, scoped to a team's
// active members, and of one kind, usage.
const maxRowBody = 262144 // characters, as team_rows_body_check

var rowKey = regexp.MustCompile(`^[0-9a-f]{0,64}$`)

// Row is a team row as the client sees it, as a sync row.
type Row struct {
	Kind      string    `json:"kind"`
	Key       string    `json:"key"`
	Body      string    `json:"body"`
	Version   int64     `json:"version"`
	UpdatedAt time.Time `json:"updatedAt"`
}

const rowColumns = `kind, key, body, version, updated_at`

func checkRow(kind, key string) string {
	if kind != "usage" {
		return "invalid_kind"
	}
	if !rowKey.MatchString(key) {
		return "invalid_key"
	}
	return ""
}

// readRowBody decodes v and checks its body, as internal/sync does.
func readRowBody(w http.ResponseWriter, r *http.Request, v any, body func() string) bool {
	if !readJSON(w, r, v) {
		return false
	}
	b := body()
	switch {
	case b == "" || strings.ContainsRune(b, 0):
		web.Error(w, http.StatusBadRequest, "invalid_body")
	case utf8.RuneCountInString(b) > maxRowBody:
		web.Error(w, http.StatusRequestEntityTooLarge, "body_too_large")
	default:
		return true
	}
	return false
}

func (h *handler) listRows(w http.ResponseWriter, r *http.Request, user, team string) {
	kind := r.URL.Query().Get("kind")
	if r.URL.Query().Has("kind") && kind != "usage" {
		web.Error(w, http.StatusBadRequest, "invalid_kind")
		return
	}
	rows, _ := h.pool.Query(r.Context(), `select `+rowColumns+` from team_rows
		where team_id = $1 and ($3 = '' or kind = $3) and `+activeCaller+`
		order by kind, key`, team, user, kind)
	list, err := pgx.CollectRows(rows, pgx.RowToStructByPos[Row])
	switch {
	case err != nil:
		web.InternalError(w, "list team rows", err)
	case len(list) > 0 || !denied(w, r, h.pool, team, user, false, "list team rows"):
		if list == nil {
			list = []Row{}
		}
		web.JSON(w, http.StatusOK, list)
	}
}

func (h *handler) insertRow(w http.ResponseWriter, r *http.Request, user, team string) {
	var in struct{ Kind, Key, Body string }
	if !readRowBody(w, r, &in, func() string { return in.Body }) {
		return
	}
	if code := checkRow(in.Kind, in.Key); code != "" {
		web.Error(w, http.StatusBadRequest, code)
		return
	}
	rows, _ := h.pool.Query(r.Context(), `insert into team_rows (team_id, kind, key, body)
		select $1, $3, $4, $5 where `+activeCaller+`
		returning `+rowColumns, team, user, in.Kind, in.Key, in.Body)
	row, err := pgx.CollectExactlyOneRow(rows, pgx.RowToStructByPos[Row])
	switch code, constraint := pgCode(err); {
	case err == nil:
		web.JSON(w, http.StatusCreated, row)
	case code == "23505":
		web.Error(w, http.StatusConflict, "exists")
	case constraint == "team_rows_limit":
		web.Error(w, http.StatusUnprocessableEntity, "row_limit")
	case !errors.Is(err, pgx.ErrNoRows):
		web.InternalError(w, "insert team row", err)
	case !denied(w, r, h.pool, team, user, false, "insert team row"):
		web.InternalError(w, "insert team row", err) // a member, yet nothing inserted
	}
}

// updateRow replaces a row's body if it is still at the version in If-Match, as /sync/rows.
func (h *handler) updateRow(w http.ResponseWriter, r *http.Request, user, team string) {
	kind, key := r.PathValue("kind"), r.PathValue("key")
	if code := checkRow(kind, key); code != "" {
		web.Error(w, http.StatusBadRequest, code)
		return
	}
	match := r.Header.Get("If-Match")
	if match == "" {
		web.Error(w, http.StatusPreconditionRequired, "if_match_required")
		return
	}
	version, err := strconv.ParseInt(strings.Trim(match, `"`), 10, 64)
	if err != nil || version < 1 {
		web.Error(w, http.StatusBadRequest, "invalid_if_match")
		return
	}
	var in struct{ Body string }
	if !readRowBody(w, r, &in, func() string { return in.Body }) {
		return
	}
	rows, _ := h.pool.Query(r.Context(), `update team_rows
		set body = $6, version = version + 1, updated_at = now()
		where team_id = $1 and kind = $3 and key = $4 and version = $5 and `+activeCaller+`
		returning `+rowColumns, team, user, kind, key, version, in.Body)
	row, err := pgx.CollectExactlyOneRow(rows, pgx.RowToStructByPos[Row])
	if err == nil {
		web.JSON(w, http.StatusOK, row)
		return
	}
	if !errors.Is(err, pgx.ErrNoRows) {
		web.InternalError(w, "update team row", err)
		return
	}
	if denied(w, r, h.pool, team, user, false, "update team row") {
		return
	}
	var exists bool
	if err := h.pool.QueryRow(r.Context(), `select exists (select 1 from team_rows
		where team_id = $1 and kind = $2 and key = $3)`, team, kind, key).Scan(&exists); err != nil {
		web.InternalError(w, "update team row", err)
		return
	}
	if exists {
		web.Error(w, http.StatusPreconditionFailed, "version_mismatch")
	} else {
		web.Error(w, http.StatusNotFound, "not_found")
	}
}

// deleteRow is idempotent for active members.
func (h *handler) deleteRow(w http.ResponseWriter, r *http.Request, user, team string) {
	kind, key := r.PathValue("kind"), r.PathValue("key")
	if code := checkRow(kind, key); code != "" {
		web.Error(w, http.StatusBadRequest, code)
		return
	}
	tag, err := h.pool.Exec(r.Context(), `delete from team_rows
		where team_id = $1 and kind = $3 and key = $4 and `+activeCaller, team, user, kind, key)
	h.idempotent(w, r, tag.RowsAffected(), err, team, user, false, "delete team row")
}
