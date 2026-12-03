package teams

import (
	"bytes"
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"sync"
	"testing"

	"github.com/jackc/pgx/v5/pgxpool"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/consent"
	"github.com/conghai20/haryx/server/api/internal/db"
	"github.com/conghai20/haryx/server/api/internal/mail"
)

// Users: A creates the team (admin), B and C join it, D is never in it.
const (
	userA = "aaaaaaaa-0000-4000-8000-000000000001"
	userB = "bbbbbbbb-0000-4000-8000-000000000002"
	userC = "cccccccc-0000-4000-8000-000000000003"
	userD = "dddddddd-0000-4000-8000-000000000004"
)

// The callers' tokens: B's carries a verified email, C's the same address unverified.
var callers = map[string]auth.User{
	userA: {ID: userA, Email: "a@example.com", EmailVerified: true},
	userB: {ID: userB, Email: "Bee@Example.com", EmailVerified: true},
	userC: {ID: userC, Email: "bee@example.com", EmailVerified: false},
	userD: {ID: userD, Email: "d@example.com", EmailVerified: true},
}

// recipientOf is a well-formed, distinct age recipient for each user and generation.
func recipientOf(user string, gen byte) string {
	alphabet := "qpzry9x8gf2tvdw0s3jn54khce6mua7l"
	return "age1" + strings.Repeat(string(alphabet[(int(user[0])+int(gen))%32]), 57) + string(alphabet[gen%32])
}

// fakeMail records what the API sends.
type fakeMail struct {
	mu   sync.Mutex
	sent []mail.Message
	err  error
}

func (f *fakeMail) Send(_ context.Context, m mail.Message) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.err != nil {
		return f.err
	}
	f.sent = append(f.sent, m)
	return nil
}

type env struct {
	t    *testing.T
	pool *pgxpool.Pool
	h    http.Handler
	mail *fakeMail
}

// newEnv migrates a fresh schema, gives every user the sync consent and a recipient, and mounts
// the team routes behind the sync consent gate as main.go does.
func newEnv(t *testing.T) *env {
	t.Helper()
	if os.Getenv("PGHOST") == "" {
		t.Skip("PGHOST not set: run server/api/test.sh")
	}
	ctx := context.Background()
	pool, err := db.Open(ctx)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(pool.Close)
	if _, err := pool.Exec(ctx, `drop schema public cascade; create schema public`); err != nil {
		t.Fatal(err)
	}
	if err := db.Migrate(ctx, pool); err != nil {
		t.Fatal(err)
	}
	store := db.NewStore(pool)
	for _, u := range []string{userA, userB, userC, userD} {
		if err := store.TouchUser(ctx, db.Visit{UserID: u}); err != nil {
			t.Fatal(err)
		}
		if _, err := pool.Exec(ctx, `insert into consents values ($1, 'sync', true, 'test', now())`, u); err != nil {
			t.Fatal(err)
		}
	}
	fm := &fakeMail{}
	e := &env{t: t, pool: pool, h: consent.Require(pool, consent.Sync, Routes(pool, fm)), mail: fm}
	for _, u := range []string{userA, userB, userC, userD} {
		e.setRecipient(u, 0)
	}
	return e
}

func (e *env) setRecipient(user string, gen byte) {
	e.t.Helper()
	rec := recipientOf(user, gen)
	e.expect(e.do(user, "PUT", "/api/v1/me/recipient", Recipient{Recipient: rec, Fingerprint: Fingerprint(rec)}), http.StatusNoContent, "")
}

// do sends a request as user ("" for none). body is a string or anything to JSON-encode.
func (e *env) do(user, method, path string, body any, headers ...string) *httptest.ResponseRecorder {
	var r io.Reader
	switch b := body.(type) {
	case nil:
	case string:
		r = strings.NewReader(b)
	default:
		raw, err := json.Marshal(b)
		if err != nil {
			e.t.Fatal(err)
		}
		r = bytes.NewReader(raw)
	}
	req := httptest.NewRequest(method, path, r)
	for i := 0; i+1 < len(headers); i += 2 {
		req.Header.Set(headers[i], headers[i+1])
	}
	if user != "" {
		req = req.WithContext(auth.WithUser(req.Context(), callers[user]))
	}
	rec := httptest.NewRecorder()
	e.h.ServeHTTP(rec, req)
	return rec
}

// expect checks the status and, for an error, the code.
func (e *env) expect(rec *httptest.ResponseRecorder, status int, code string) {
	e.t.Helper()
	if rec.Code != status {
		e.t.Fatalf("status %d, want %d: %s", rec.Code, status, rec.Body)
	}
	if code == "" {
		return
	}
	var got struct{ Error string }
	if err := json.Unmarshal(rec.Body.Bytes(), &got); err != nil || got.Error != code {
		e.t.Fatalf("error %q, want %q: %s", got.Error, code, rec.Body)
	}
}

func decode[T any](t *testing.T, rec *httptest.ResponseRecorder) T {
	t.Helper()
	var v T
	if err := json.Unmarshal(rec.Body.Bytes(), &v); err != nil {
		t.Fatalf("decode %s: %v", rec.Body, err)
	}
	return v
}

// count is a single count(*) query.
func (e *env) count(sql string, args ...any) int {
	e.t.Helper()
	var n int
	if err := e.pool.QueryRow(context.Background(), sql, args...).Scan(&n); err != nil {
		e.t.Fatal(err)
	}
	return n
}

// createTeam makes a team with user as its admin.
func (e *env) createTeam(user, name string) string {
	e.t.Helper()
	rec := e.do(user, "POST", "/api/v1/teams", map[string]string{"name": name, "label": "label-" + user[:1]})
	e.expect(rec, http.StatusCreated, "")
	return decode[Detail](e.t, rec).TeamID
}

// codeInvite makes a code invite and returns its code.
func (e *env) codeInvite(admin, team string, body map[string]any) NewInvite {
	e.t.Helper()
	rec := e.do(admin, "POST", "/api/v1/teams/"+team+"/invites", body)
	e.expect(rec, http.StatusCreated, "")
	return decode[NewInvite](e.t, rec)
}

// join joins user to team through a fresh code invite; with approve, the admin approves them.
func (e *env) join(admin, team, user string, approve bool) {
	e.t.Helper()
	inv := e.codeInvite(admin, team, map[string]any{"maxUses": 1})
	e.expect(e.do(user, "POST", "/api/v1/teams/join", map[string]string{"code": *inv.Code, "label": "label-" + user[:1]}), http.StatusOK, "")
	if approve {
		e.expect(e.do(admin, "POST", "/api/v1/teams/"+team+"/members/"+user+"/approve", nil), http.StatusNoContent, "")
	}
}

// b64 is a valid base64 body.
const b64 = "c2VhbGVk"
