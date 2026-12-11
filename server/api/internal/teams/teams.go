// Package teams serves team share (docs/team-share-plan.md, "Contract"): the caller's public
// recipient, teams, members, invites, shares and their labels, team keys and team-scoped usage
// rows. The server holds ciphertext and team metadata, never a token.
//
// Every statement that reads or writes a team's rows carries the caller's membership and role
// check itself (activeCaller, adminCaller), so a membership that changes between two statements
// can never let a request through. When a statement touches nothing, a second read only decides
// which error to answer. Errors are {"error": "<code>"} (internal/web).
package teams

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"net/http"
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"
	"github.com/jackc/pgx/v5/pgxpool"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/db"
	"github.com/conghai20/haryx/server/api/internal/mail"
	"github.com/conghai20/haryx/server/api/internal/web"
)

// The membership checks every team statement carries: $1 is the team, $2 the caller.
const (
	activeCaller = `exists (select 1 from team_members
		where team_id = $1 and user_id = $2 and status = 'active')`
	adminCaller = `exists (select 1 from team_members
		where team_id = $1 and user_id = $2 and status = 'active' and role = 'admin')`
)

const (
	maxRequest  = 1 << 20 // bytes of a request: a full row body, JSON-escaped, fits
	maxNameLen  = 64      // characters of a team name or member label, as the migration checks
	maxMembers  = 20      // per team, as team_members_limit
	JoinBaseURL = "https://haryx.wecoap.com/platform/join"
)

var uuidRE = regexp.MustCompile(`^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$`)

// querier is a pool or a transaction.
type querier interface {
	db.Querier
	QueryRow(ctx context.Context, sql string, args ...any) pgx.Row
}

type handler struct {
	pool *pgxpool.Pool
	mail mail.Sender // nil: invites are not mailed, and answer emailed:false
}

// Routes serves /api/v1/me/recipient and /api/v1/teams…. It is one handler so that the sync
// consent gate wraps all of it at once. sender may be nil.
func Routes(pool *pgxpool.Pool, sender mail.Sender) http.Handler {
	h := &handler{pool: pool, mail: sender}
	mux := http.NewServeMux()
	mux.HandleFunc("PUT /api/v1/me/recipient", h.as(h.putRecipient))

	mux.HandleFunc("GET /api/v1/teams", h.as(h.list))
	mux.HandleFunc("POST /api/v1/teams", h.as(h.create))
	mux.HandleFunc("POST /api/v1/teams/join", h.as(h.join))
	mux.HandleFunc("GET /api/v1/teams/{team}", h.in(h.show))
	mux.HandleFunc("PATCH /api/v1/teams/{team}", h.in(h.rename))
	mux.HandleFunc("DELETE /api/v1/teams/{team}", h.in(h.deleteTeam))

	mux.HandleFunc("POST /api/v1/teams/{team}/invites", h.in(h.invite))
	mux.HandleFunc("DELETE /api/v1/teams/{team}/invites/{invite}", h.in(h.revokeInvite))

	mux.HandleFunc("POST /api/v1/teams/{team}/members/{user}/approve", h.in(h.approve))
	mux.HandleFunc("PATCH /api/v1/teams/{team}/members/{user}", h.in(h.setRole))
	mux.HandleFunc("DELETE /api/v1/teams/{team}/members/{user}", h.in(h.removeMember))

	mux.HandleFunc("GET /api/v1/teams/{team}/shares", h.in(h.listShares))
	mux.HandleFunc("PUT /api/v1/teams/{team}/shares/{share}/{member}", h.in(h.putShare))
	mux.HandleFunc("DELETE /api/v1/teams/{team}/shares/{share}", h.in(h.deleteShare))
	mux.HandleFunc("DELETE /api/v1/teams/{team}/shares/{share}/{member}", h.in(h.deleteShareRow))

	mux.HandleFunc("GET /api/v1/teams/{team}/share-labels", h.in(h.listLabels))
	mux.HandleFunc("PUT /api/v1/teams/{team}/share-labels/{share}", h.in(h.putLabel))

	mux.HandleFunc("GET /api/v1/teams/{team}/keys/me", h.in(h.myKey))
	mux.HandleFunc("PUT /api/v1/teams/{team}/keys", h.in(h.putKeys))

	mux.HandleFunc("GET /api/v1/teams/{team}/rows", h.in(h.listRows))
	mux.HandleFunc("POST /api/v1/teams/{team}/rows", h.in(h.insertRow))
	// {key...}, not {key}: the empty key is a real one, as in /sync/rows.
	mux.HandleFunc("PUT /api/v1/teams/{team}/rows/{kind}/{key...}", h.in(h.updateRow))
	mux.HandleFunc("DELETE /api/v1/teams/{team}/rows/{kind}/{key...}", h.in(h.deleteRow))

	mux.HandleFunc("/", func(w http.ResponseWriter, _ *http.Request) {
		web.Error(w, http.StatusNotFound, "not_found")
	})
	return mux
}

// as hands the handler the caller.
func (h *handler) as(fn func(http.ResponseWriter, *http.Request, auth.User)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if user, ok := auth.Caller(w, r); ok {
			fn(w, r, user)
		}
	}
}

// in hands the handler the caller's id and the {team} of the path, checked to be a UUID. A
// malformed team id is a team the caller is not in.
func (h *handler) in(fn func(w http.ResponseWriter, r *http.Request, user, team string)) http.HandlerFunc {
	return h.as(func(w http.ResponseWriter, r *http.Request, user auth.User) {
		team, ok := pathID(r, "team")
		if !ok {
			web.Error(w, http.StatusNotFound, "not_member")
			return
		}
		fn(w, r, user.ID, team)
	})
}

// pathID is the path value name as a lowercase UUID, or false.
func pathID(r *http.Request, name string) (string, bool) {
	v := r.PathValue(name)
	if !uuidRE.MatchString(v) {
		return "", false
	}
	return strings.ToLower(v), true
}

// role is the caller's role in an active membership of team, or "" when they have none.
func role(ctx context.Context, q querier, team, user string) (string, error) {
	var got string
	err := q.QueryRow(ctx, `select role from team_members
		where team_id = $1 and user_id = $2 and status = 'active'`, team, user).Scan(&got)
	if errors.Is(err, pgx.ErrNoRows) {
		return "", nil
	}
	return got, err
}

// denied answers not_member (404) or, when admin is needed, not_admin (403), and reports true;
// it reports false when the caller has the access, so the statement failed for another reason.
func denied(w http.ResponseWriter, r *http.Request, q querier, team, user string, admin bool, what string) bool {
	got, err := role(r.Context(), q, team, user)
	switch {
	case err != nil:
		web.InternalError(w, what, err)
	case got == "":
		web.Error(w, http.StatusNotFound, "not_member")
	case admin && got != "admin":
		web.Error(w, http.StatusForbidden, "not_admin")
	default:
		return false
	}
	return true
}

// readJSON decodes the request body into v. It writes the error itself and reports whether to
// go on.
func readJSON(w http.ResponseWriter, r *http.Request, v any) bool {
	err := json.NewDecoder(http.MaxBytesReader(w, r.Body, maxRequest)).Decode(v)
	var maxErr *http.MaxBytesError
	switch {
	case err == nil:
		return true
	case errors.As(err, &maxErr):
		web.Error(w, http.StatusRequestEntityTooLarge, "body_too_large")
	default:
		web.Error(w, http.StatusBadRequest, "invalid_json")
	}
	return false
}

// cleanName is a team name or member label with surrounding space trimmed, or false when it is
// empty, too long, or holds control characters.
func cleanName(s string) (string, bool) {
	s = strings.TrimSpace(s)
	if s == "" || utf8.RuneCountInString(s) > maxNameLen || !utf8.ValidString(s) {
		return "", false
	}
	for _, c := range s {
		if unicode.IsControl(c) {
			return "", false
		}
	}
	return s, true
}

// isBase64 reports whether s is non-empty standard base64 of at most limit characters: share
// bodies and wrapped keys are age ciphertext, base64.
func isBase64(s string, limit int) bool {
	if s == "" || len(s) > limit {
		return false
	}
	_, err := base64.StdEncoding.DecodeString(s)
	return err == nil
}

// pgCode is the Postgres error's SQLSTATE and constraint, or empty strings.
func pgCode(err error) (code, constraint string) {
	var pgErr *pgconn.PgError
	if errors.As(err, &pgErr) {
		return pgErr.Code, pgErr.ConstraintName
	}
	return "", ""
}

// noContent answers 204.
func noContent(w http.ResponseWriter) { w.WriteHeader(http.StatusNoContent) }
