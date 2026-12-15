// haryx-api: the HaryX API. It verifies WeCoAp SSO tokens and owns the HaryX Postgres.
//
// Configuration is the environment that deploy/compose.yaml sets: HARYX_SSO_ISSUER, and the
// libpq variables (PGHOST, PGPORT, PGDATABASE, PGUSER, PGPASSWORD). Optional: the SMTP settings
// (internal/mail), HARYX_PLATFORM_URL and HARYX_API_URL (the public URLs mail links to), and
// HARYX_POLICY_VERSION (HaryX's privacy policy version in force; unset, no policy notice is
// mailed). It listens on :8080.
package main

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"os"
	"os/signal"
	"regexp"
	"strings"
	"syscall"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/consent"
	"github.com/conghai20/haryx/server/api/internal/db"
	"github.com/conghai20/haryx/server/api/internal/export"
	"github.com/conghai20/haryx/server/api/internal/machines"
	"github.com/conghai20/haryx/server/api/internal/mail"
	"github.com/conghai20/haryx/server/api/internal/objstore"
	"github.com/conghai20/haryx/server/api/internal/releases"
	syncapi "github.com/conghai20/haryx/server/api/internal/sync"
	"github.com/conghai20/haryx/server/api/internal/teams"
	"github.com/conghai20/haryx/server/api/internal/web"
)

const (
	addr            = ":8080"
	shutdownTimeout = 10 * time.Second
	healthTimeout   = 2 * time.Second
	sweepEvery      = time.Hour

	// userRetention: a user with no request for this long is deleted with all their data (plan
	// A10). It is how a deleted WeCoAp ID's data is erased. The privacy policy states it.
	userRetention = 365 * 24 * time.Hour

	defaultPlatformURL = "https://haryx.wecoap.com/platform/"
	defaultAPIURL      = "https://haryx.wecoap.com/api/v1/"
)

// env is the variable's value, or def when it is unset or empty.
func env(name, def string) string {
	if v := os.Getenv(name); v != "" {
		return v
	}
	return def
}

func main() {
	slog.SetDefault(slog.New(slog.NewJSONHandler(os.Stdout, nil)))
	if err := run(); err != nil {
		slog.Error("haryx-api stopped", "err", err)
		os.Exit(1)
	}
}

func run() error {
	issuer := os.Getenv("HARYX_SSO_ISSUER")
	if issuer == "" {
		return errors.New("HARYX_SSO_ISSUER is not set")
	}
	smtp, err := mail.FromEnv()
	if err != nil {
		return err
	}
	platform := env("HARYX_PLATFORM_URL", defaultPlatformURL)
	apiURL := env("HARYX_API_URL", defaultAPIURL)
	if !strings.HasPrefix(apiURL, "https://") && !strings.HasPrefix(apiURL, "http://") || !strings.HasSuffix(apiURL, "/") ||
		strings.ContainsAny(apiURL, "<> \r\n") {
		return fmt.Errorf("HARYX_API_URL %q is not an http(s) URL ending in /", apiURL)
	}
	policy := os.Getenv("HARYX_POLICY_VERSION")
	if policy != "" && !consent.ValidVersion(policy) {
		return fmt.Errorf("HARYX_POLICY_VERSION %q is not a policy version", policy)
	}
	files, err := objstore.New(objstore.Config{
		Internal:  os.Getenv("HARYX_S3_ENDPOINT"),
		Public:    os.Getenv("HARYX_S3_PUBLIC_URL"),
		Bucket:    env("HARYX_S3_BUCKET", "haryx-profiles"),
		Region:    env("HARYX_S3_REGION", "us-east-1"),
		AccessKey: os.Getenv("HARYX_S3_ACCESS_KEY"),
		SecretKey: os.Getenv("HARYX_S3_SECRET_KEY"),
	})
	if err != nil {
		return fmt.Errorf("profile store (HARYX_S3_*): %w", err)
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	pool, err := db.Open(ctx)
	if err != nil {
		return err
	}
	defer pool.Close()
	if err := db.Migrate(ctx, pool); err != nil {
		return fmt.Errorf("migrate: %w", err)
	}
	if err := files.EnsureBucket(ctx); err != nil {
		return fmt.Errorf("profile store: %w", err)
	}
	go syncapi.Sweep(ctx, pool, files, time.Minute)
	store := db.NewStore(pool)
	latest := releases.New(releases.GitHubLatest)
	go sweep(ctx, store, announce{policy: policy, latest: latest.Get})
	// One SMTP for account mail (the outbox) and team invites. A nil *SMTP would be a non-nil Sender.
	var sender mail.Sender
	outbox := &mail.Outbox{Pool: pool, Platform: platform, API: apiURL, Retention: userRetention}
	if smtp != nil {
		sender = smtp
		outbox.Sender = smtp
	} else {
		slog.Warn("HARYX_SMTP_HOST is not set: account mail and invite mail are off")
	}
	go outbox.Run(ctx)

	srv := &http.Server{
		Addr:              addr,
		Handler:           routes(pool, files, store, auth.NewRemote(issuer, store.IsRevoked), latest, sender),
		ReadHeaderTimeout: 10 * time.Second,
		ReadTimeout:       time.Minute, // profile uploads are up to 10 MB
		WriteTimeout:      time.Minute,
		IdleTimeout:       2 * time.Minute,
	}
	errs := make(chan error, 1)
	go func() { errs <- srv.ListenAndServe() }()
	slog.Info("haryx-api listening", "addr", addr, "issuer", issuer)

	select {
	case err := <-errs:
		return err
	case <-ctx.Done():
	}
	shutdown, cancel := context.WithTimeout(context.Background(), shutdownTimeout)
	defer cancel()
	return srv.Shutdown(shutdown)
}

// routes: /api/v1/health, /api/v1/releases/latest and /api/v1/mail/unsubscribe (its token is the
// credential) are open; everything else under /api/v1/ needs a valid token, and touches the
// caller's users row.
func routes(pool *pgxpool.Pool, files objstore.Store, store *db.Store, verifier *auth.Verifier, latest http.Handler, sender mail.Sender) http.Handler {
	api := http.NewServeMux()
	api.HandleFunc("/", func(w http.ResponseWriter, _ *http.Request) {
		web.Error(w, http.StatusNotFound, "not_found")
	})
	consents := consent.Routes(pool)
	api.Handle("/api/v1/consents", consents)
	api.Handle("/api/v1/consents/", consents)
	// Sync rows and profiles answer 403 consent_required without the sync consent.
	data := consent.Require(pool, consent.Sync, syncapi.Routes(pool, files))
	api.Handle("/api/v1/sync/", data)
	api.Handle("/api/v1/profiles", data)
	api.Handle("/api/v1/profiles/", data)
	// Team share is sync data too: shares are sealed to the sync key.
	team := consent.Require(pool, consent.Sync, teams.Routes(pool, sender))
	api.Handle("/api/v1/me/recipient", team)
	api.Handle("/api/v1/teams", team)
	api.Handle("/api/v1/teams/", team)
	// The heartbeat answers 403 consent_required without the machines consent; the list does not.
	registry := machines.Routes(pool)
	api.Handle("/api/v1/machines", registry)
	api.Handle("/api/v1/machines/", registry)
	api.Handle("GET /api/v1/me/export", export.Handler(pool))

	mux := http.NewServeMux()
	mux.HandleFunc("GET /api/v1/health", health(pool))
	mux.Handle("GET /api/v1/releases/latest", latest)
	unsubscribe := consent.Unsubscribe(pool)
	mux.Handle("GET /api/v1/mail/unsubscribe", unsubscribe)
	mux.Handle("POST /api/v1/mail/unsubscribe", unsubscribe)
	mux.Handle("/api/v1/", verifier.Middleware(touchUser(store, api)))
	return mux
}

// touchUser keeps the caller's users row alive (plan A10) and queues the welcome and new sign-in
// mail. Without the row a handler's insert would break the foreign key, so a failure stops the
// request.
func touchUser(store *db.Store, next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		user, _ := auth.FromContext(r.Context())
		visit := db.Visit{
			UserID: user.ID, SessionID: user.SessionID, Email: user.Email, Locale: user.Locale,
			IsMachine: user.Client == "haryx-cli",
		}
		if err := store.TouchUser(r.Context(), visit); err != nil {
			slog.Error("touch user", "err", err)
			web.Error(w, http.StatusServiceUnavailable, "unavailable")
			return
		}
		next.ServeHTTP(w, r)
	})
}

func health(pool *pgxpool.Pool) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		ctx, cancel := context.WithTimeout(r.Context(), healthTimeout)
		defer cancel()
		if err := pool.Ping(ctx); err != nil {
			slog.Error("health: postgres", "err", err)
			web.Error(w, http.StatusServiceUnavailable, "database_unavailable")
			return
		}
		web.JSON(w, http.StatusOK, map[string]string{"status": "ok"})
	}
}

// announce is what the sweep mails about besides deletion: the privacy policy version in force
// ("" for none) and the latest release.
type announce struct {
	policy string
	latest func() (*releases.Release, error)
}

// releaseTag is a tag the release mail may name.
var releaseTag = regexp.MustCompile(`^[0-9A-Za-z][0-9A-Za-z.+-]{0,63}$`)

// sweep, at start and then hourly: deletion warnings, the policy and release mail, inactive users
// (with their data), the emails of invites that can no longer be accepted, and expired revocations.
func sweep(ctx context.Context, store *db.Store, a announce) {
	ticker := time.NewTicker(sweepEvery)
	defer ticker.Stop()
	for {
		sweepOnce(ctx, store, a)
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
		}
	}
}

func sweepOnce(ctx context.Context, store *db.Store, a announce) {
	if n, err := store.QueueRetentionWarnings(ctx, userRetention); err != nil {
		slog.Error("queue deletion warnings", "err", err)
	} else if n > 0 {
		slog.Info("queued deletion warnings", "queued", n)
	}
	if a.policy != "" {
		if n, err := store.QueuePolicyNotices(ctx, a.policy); err != nil {
			slog.Error("queue policy notices", "err", err)
		} else if n > 0 {
			slog.Info("queued policy notices", "queued", n, "version", a.policy)
		}
	}
	announceRelease(ctx, store, a.latest)
	if n, err := store.DeleteInactiveUsers(ctx, userRetention); err != nil {
		slog.Error("sweep inactive users", "err", err)
	} else if n > 0 {
		slog.Info("deleted inactive users", "deleted", n)
	}
	if n, err := store.ClearInviteEmails(ctx); err != nil {
		slog.Warn("sweep invite emails", "err", err)
	} else if n > 0 {
		slog.Info("cleared expired invite emails", "cleared", n)
	}
	if n, err := store.DeleteExpiredRevocations(ctx); err != nil {
		slog.Warn("sweep revoked sessions", "err", err)
	} else if n > 0 {
		slog.Info("swept revoked sessions", "deleted", n)
	}
}

// announceRelease queues the release mail when the latest release is a new one. A failed lookup
// waits for the next sweep.
func announceRelease(ctx context.Context, store *db.Store, latest func() (*releases.Release, error)) {
	if latest == nil {
		return
	}
	release, err := latest()
	if err != nil {
		slog.Warn("release mail: latest release", "err", err)
		return
	}
	if !releaseTag.MatchString(release.Tag) {
		slog.Warn("release mail: unexpected tag", "tag", release.Tag)
		return
	}
	url := release.HTMLURL
	if !strings.HasPrefix(url, "https://") || strings.ContainsAny(url, " \r\n<>") {
		url = ""
	}
	if n, err := store.QueueReleaseMail(ctx, release.Tag, url); err != nil {
		slog.Error("queue release mail", "err", err)
	} else if n > 0 {
		slog.Info("queued release mail", "queued", n, "tag", release.Tag)
	}
}
