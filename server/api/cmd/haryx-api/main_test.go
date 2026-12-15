package main

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"os"
	"syscall"
	"testing"
	"time"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/db"
	"github.com/conghai20/haryx/server/api/internal/objstore"
	"github.com/conghai20/haryx/server/api/internal/releases"
)

// fakeStore points the profile store at a stand-in that answers 200 to everything (the bucket
// check is all run does with it).
func fakeStore(t *testing.T) {
	t.Helper()
	s3 := httptest.NewServer(http.HandlerFunc(func(http.ResponseWriter, *http.Request) {}))
	t.Cleanup(s3.Close)
	t.Setenv("HARYX_S3_ENDPOINT", s3.URL)
	t.Setenv("HARYX_S3_PUBLIC_URL", "https://files.example.com")
	t.Setenv("HARYX_S3_ACCESS_KEY", "a")
	t.Setenv("HARYX_S3_SECRET_KEY", "s")
}

func TestRunRefusesBadMailConfig(t *testing.T) {
	t.Setenv("HARYX_SSO_ISSUER", "http://127.0.0.1:1/realms/wecoap")
	fakeStore(t)
	for name, value := range map[string]string{
		"HARYX_API_URL":        "ftp://haryx.example/api/v1/",
		"HARYX_POLICY_VERSION": "not a version",
	} {
		t.Run(name, func(t *testing.T) {
			t.Setenv(name, value)
			if err := run(); err == nil {
				t.Fatalf("run started with %s=%q", name, value)
			}
		})
	}
	t.Setenv("HARYX_API_URL", "https://haryx.example/api/v1") // no trailing slash
	if err := run(); err == nil {
		t.Fatal("run started with an API URL not ending in /")
	}
}

func TestSweepAnnounces(t *testing.T) {
	if os.Getenv("PGHOST") == "" {
		t.Skip("PGHOST not set: run server/api/test.sh")
	}
	ctx := context.Background()
	pool, err := db.Open(ctx)
	if err != nil {
		t.Fatal(err)
	}
	defer pool.Close()
	if _, err := pool.Exec(ctx, `drop schema public cascade; create schema public`); err != nil {
		t.Fatal(err)
	}
	if err := db.Migrate(ctx, pool); err != nil {
		t.Fatal(err)
	}
	store := db.NewStore(pool)
	const user = "3f0c6a52-6a3e-4d2b-9a57-0b7d1d6f9e21"
	if err := store.TouchUser(ctx, db.Visit{UserID: user, Email: "a@example.com"}); err != nil {
		t.Fatal(err)
	}
	if _, err := pool.Exec(ctx, `delete from mail_outbox;
		insert into consents values ('`+user+`', 'mail_releases', true, '2026-11-01', now())`); err != nil {
		t.Fatal(err)
	}
	queued := func(kind string) int {
		var n int
		_ = pool.QueryRow(ctx, `select count(*) from mail_outbox where kind = $1`, kind).Scan(&n)
		return n
	}
	release := func(tag string) announce {
		return announce{latest: func() (*releases.Release, error) {
			return &releases.Release{Tag: tag, HTMLURL: "https://github.com/conghai20/haryx/releases/tag/" + tag}, nil
		}}
	}

	sweepOnce(ctx, store, release("v0.3.15")) // the first run only records the tag
	sweepOnce(ctx, store, release("v0.3.15"))
	if n := queued("release"); n != 0 {
		t.Fatalf("first run queued %d release mails", n)
	}
	sweepOnce(ctx, store, release("v0.3.16"))
	sweepOnce(ctx, store, release("v0.3.16"))
	if n := queued("release"); n != 1 {
		t.Fatalf("a new release queued %d mails, want 1", n)
	}
	var url string
	_ = pool.QueryRow(ctx, `select data->>'url' from mail_outbox where kind = 'release'`).Scan(&url)
	if url != "https://github.com/conghai20/haryx/releases/tag/v0.3.16" {
		t.Errorf("release url %q", url)
	}
	// A failed lookup, or a tag that is not one, changes nothing.
	sweepOnce(ctx, store, announce{latest: func() (*releases.Release, error) { return nil, errors.New("down") }})
	sweepOnce(ctx, store, release("v1\nBcc: x"))
	var tag string
	_ = pool.QueryRow(ctx, `select tag from release_announced`).Scan(&tag)
	if tag != "v0.3.16" || queued("release") != 1 {
		t.Fatalf("after a failed lookup: tag %q, %d mails", tag, queued("release"))
	}
	// A release URL that is not https is left out.
	sweepOnce(ctx, store, announce{latest: func() (*releases.Release, error) {
		return &releases.Release{Tag: "v0.3.17", HTMLURL: "javascript:alert(1)"}, nil
	}})
	_ = pool.QueryRow(ctx, `select data->>'url' from mail_outbox where data->>'tag' = 'v0.3.17'`).Scan(&url)
	if url != "" {
		t.Errorf("non-https release url kept: %q", url)
	}

	// The policy notice: off without a version, then once per version.
	sweepOnce(ctx, store, announce{})
	if n := queued("policy_changed"); n != 0 {
		t.Fatalf("policy notice with no version: %d", n)
	}
	for range 2 {
		sweepOnce(ctx, store, announce{policy: "2027-01-01"})
	}
	if n := queued("policy_changed"); n != 1 {
		t.Fatalf("policy notices: %d, want 1", n)
	}
}

func TestRoutes(t *testing.T) {
	if os.Getenv("PGHOST") == "" {
		t.Skip("PGHOST not set: run server/api/test.sh")
	}
	ctx := context.Background()
	pool, err := db.Open(ctx)
	if err != nil {
		t.Fatal(err)
	}
	defer pool.Close()
	if err := db.Migrate(ctx, pool); err != nil {
		t.Fatal(err)
	}
	store := db.NewStore(pool)
	// Nothing listens on the issuer: no request below gets as far as a key lookup.
	latest := http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(http.StatusTeapot) })
	h := routes(pool, objstore.NewMemory(), store, auth.NewRemote("http://127.0.0.1:1/realms/wecoap", store.IsRevoked), latest, nil)

	get := func(path, authz string) *httptest.ResponseRecorder {
		req := httptest.NewRequest(http.MethodGet, path, nil)
		if authz != "" {
			req.Header.Set("Authorization", authz)
		}
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, req)
		return rec
	}

	if rec := get("/api/v1/health", ""); rec.Code != http.StatusOK || rec.Body.String() != "{\"status\":\"ok\"}\n" {
		t.Errorf("health: %d %s", rec.Code, rec.Body)
	}
	if rec := get("/api/v1/releases/latest", ""); rec.Code != http.StatusTeapot {
		t.Errorf("releases/latest is open: %d", rec.Code)
	}
	if rec := get("/api/v1/mail/unsubscribe?t=x", ""); rec.Code != http.StatusOK {
		t.Errorf("mail/unsubscribe is open: %d", rec.Code)
	}
	for _, path := range []string{"/api/v1/sync/rows", "/api/v1/machines", "/api/v1/me/export", "/api/v1/anything", "/api/v1/"} {
		if rec := get(path, ""); rec.Code != http.StatusUnauthorized {
			t.Errorf("%s without a token: %d, want 401", path, rec.Code)
		}
	}
	if rec := get("/api/v1/sync/rows", "Bearer x.y.z"); rec.Code != http.StatusUnauthorized {
		t.Errorf("bad token: %d, want 401", rec.Code)
	}
	if rec := get("/elsewhere", ""); rec.Code != http.StatusNotFound {
		t.Errorf("outside /api/v1/: %d, want 404", rec.Code)
	}

	// An authenticated request creates the caller's users row before its handler runs.
	const caller = "3f0c6a52-6a3e-4d2b-9a57-0b7d1d6f9e21"
	reached := false
	touched := touchUser(store, http.HandlerFunc(func(http.ResponseWriter, *http.Request) {
		var n int
		_ = pool.QueryRow(ctx, `select count(*) from users where user_id = $1`, caller).Scan(&n)
		reached = n == 1
	}))
	authed := func() *httptest.ResponseRecorder {
		req := httptest.NewRequest(http.MethodGet, "/api/v1/sync/rows", nil)
		req = req.WithContext(auth.WithUser(req.Context(), auth.User{ID: caller}))
		rec := httptest.NewRecorder()
		touched.ServeHTTP(rec, req)
		return rec
	}
	if rec := authed(); rec.Code != http.StatusOK || !reached {
		t.Errorf("touch: %d, handler saw the users row: %v", rec.Code, reached)
	}

	// A user idle past the retention goes, with a 364-day-idle one kept.
	const recent = "0d5e8f8e-1111-4c2b-8a57-0b7d1d6f9e22"
	if _, err := pool.Exec(ctx, `update users set last_seen = now() - interval '400 days';
		insert into users (user_id, last_seen) values ('`+recent+`', now() - interval '364 days')`); err != nil {
		t.Fatal(err)
	}
	sweepOnce(ctx, store, announce{})
	var users int
	_ = pool.QueryRow(ctx, `select count(*) from users where user_id = $1`, recent).Scan(&users)
	if users != 1 {
		t.Error("sweep deleted a user idle for 364 days")
	}
	if _, err := pool.Exec(ctx, `delete from users where user_id = $1`, recent); err != nil {
		t.Fatal(err)
	}
	// The loop itself returns once its context is done.
	stopped, cancel := context.WithCancel(ctx)
	cancel()
	sweep(stopped, store, announce{})
	_ = pool.QueryRow(ctx, `select count(*) from users`).Scan(&users)
	if users != 0 {
		t.Errorf("sweep left %d users idle for 400 days", users)
	}

	pool.Close()
	// With the database gone the sweep logs and carries on.
	sweepOnce(ctx, store, announce{policy: "2027-01-01", latest: func() (*releases.Release, error) {
		return &releases.Release{Tag: "v9"}, nil
	}})
	if rec := get("/api/v1/health", ""); rec.Code != http.StatusServiceUnavailable {
		t.Errorf("health with the database gone: %d, want 503", rec.Code)
	}
	reached = false
	if rec := authed(); rec.Code != http.StatusServiceUnavailable || reached {
		t.Errorf("touch with the database gone: %d, handler ran: %v", rec.Code, reached)
	}
}

// The whole binary: migrate, listen on :8080, answer health, and stop cleanly on SIGTERM.
func TestRunServesAndShutsDown(t *testing.T) {
	if os.Getenv("PGHOST") == "" {
		t.Skip("PGHOST not set: run server/api/test.sh")
	}
	t.Setenv("HARYX_SSO_ISSUER", "http://127.0.0.1:1/realms/wecoap")
	fakeStore(t)
	done := make(chan error, 1)
	go func() { done <- run() }()

	deadline := time.Now().Add(10 * time.Second)
	for {
		res, err := http.Get("http://127.0.0.1:8080/api/v1/health")
		if err == nil {
			res.Body.Close()
			if res.StatusCode != http.StatusOK {
				t.Fatalf("health: %d", res.StatusCode)
			}
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("never answered: %v", err)
		}
		time.Sleep(50 * time.Millisecond)
	}
	// The handler is installed before the listener, so the signal cannot kill the test binary.
	if err := syscall.Kill(os.Getpid(), syscall.SIGTERM); err != nil {
		t.Fatal(err)
	}
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("run: %v", err)
		}
	case <-time.After(15 * time.Second):
		t.Fatal("no shutdown after SIGTERM")
	}
}

func TestRunNeedsIssuer(t *testing.T) {
	t.Setenv("HARYX_SSO_ISSUER", "")
	if err := run(); err == nil {
		t.Fatal("run started without HARYX_SSO_ISSUER")
	}
}
