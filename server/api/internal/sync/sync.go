// Package sync serves the caller's end-to-end encrypted sync rows and profile files (plan task 6).
// It replaces Supabase's sync_rows table and profiles bucket. There is no row-level security to
// lean on: every query names the caller's user_id.
//
// JSON field names are camelCase, as in packages/contracts/haryx. Times are RFC 3339. Errors are
// {"error": "<code>"} (internal/web).
package sync

import (
	"errors"
	"fmt"
	"net/http"

	"github.com/jackc/pgx/v5/pgconn"
	"github.com/jackc/pgx/v5/pgxpool"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/objstore"
	"github.com/conghai20/haryx/server/api/internal/web"
)

type handler struct {
	pool  *pgxpool.Pool
	store objstore.Store
}

// Routes serves /api/v1/sync/ and /api/v1/profiles. It is one handler so that the consent gate
// (task 7) can wrap all of it at once.
func Routes(pool *pgxpool.Pool, store objstore.Store) http.Handler {
	h := &handler{pool: pool, store: store}
	mux := http.NewServeMux()
	mux.HandleFunc("GET /api/v1/sync/rows", h.as(h.listRows))
	mux.HandleFunc("POST /api/v1/sync/rows", h.as(h.insertRow))
	mux.HandleFunc("DELETE /api/v1/sync/rows", h.as(h.deleteAllRows))
	// {key...}, not {key}: the empty key is a real one (`/api/v1/sync/rows/settings/`).
	mux.HandleFunc("PUT /api/v1/sync/rows/{kind}/{key...}", h.as(h.updateRow))
	mux.HandleFunc("DELETE /api/v1/sync/rows/{kind}/{key...}", h.as(h.deleteRow))
	mux.HandleFunc("GET /api/v1/profiles", h.as(h.listProfiles))
	mux.HandleFunc("PUT /api/v1/profiles/{name}", h.as(h.putProfile))
	mux.HandleFunc("GET /api/v1/profiles/{name}", h.as(h.getProfile))
	mux.HandleFunc("DELETE /api/v1/profiles/{name}", h.as(h.deleteProfile))
	mux.HandleFunc("GET /api/v1/profiles/{name}/url", h.as(h.downloadURL))
	mux.HandleFunc("POST /api/v1/profiles/{name}/uploads", h.as(h.startUpload))
	mux.HandleFunc("POST /api/v1/profiles/{name}/uploads/{upload}/parts/{part}", h.as(h.partURL))
	mux.HandleFunc("POST /api/v1/profiles/{name}/uploads/{upload}/complete", h.as(h.completeUpload))
	mux.HandleFunc("DELETE /api/v1/profiles/{name}/uploads/{upload}", h.as(h.abortUpload))
	mux.HandleFunc("/", func(w http.ResponseWriter, _ *http.Request) {
		web.Error(w, http.StatusNotFound, "not_found")
	})
	return mux
}

// as hands the handler the caller's user id.
func (h *handler) as(fn func(http.ResponseWriter, *http.Request, string)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if user, ok := auth.Caller(w, r); ok {
			fn(w, r, user.ID)
		}
	}
}

// session is the caller's Keycloak session, "" when the token has none.
func session(r *http.Request) string {
	user, _ := auth.FromContext(r.Context())
	return user.SessionID
}

// firstUpload is the tail of a `with w as (<an upload> returning …)` statement: when w wrote a row
// and it is the first upload of the caller's sign-in session (seen_sessions, machines only), it
// marks the session and queues the first-upload notice. The user's very first uploading session
// is not news, as the welcome covers the first sign-in. $1 is the user, $<sid> the session. The
// delay is db.newSignInDelay's: time for the machine's heartbeat, so the mail can name it.
func firstUpload(sid int) string {
	return fmt.Sprintf(`, up as (
			update seen_sessions set first_upload_at = now()
			where session_id = $%[1]d and user_id = $1 and first_upload_at is null and exists (select 1 from w)
			returning session_id
		), notice as (
			insert into mail_outbox (user_id, kind, data, send_after)
			select $1, 'first_upload', jsonb_build_object('sessionId', session_id, 'at', now()), now() + interval '2 minutes'
			from up
			where exists (select 1 from seen_sessions o
				where o.user_id = $1 and o.session_id <> up.session_id and o.first_upload_at is not null)
		)`, sid)
}

// pgCode is the Postgres error's SQLSTATE and constraint, or empty strings.
func pgCode(err error) (code, constraint string) {
	var pgErr *pgconn.PgError
	if errors.As(err, &pgErr) {
		return pgErr.Code, pgErr.ConstraintName
	}
	return "", ""
}

func tooLarge(err error) bool {
	var maxErr *http.MaxBytesError
	return errors.As(err, &maxErr)
}
