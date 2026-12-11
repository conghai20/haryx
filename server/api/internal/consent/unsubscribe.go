package consent

import (
	"crypto/subtle"
	"errors"
	"html/template"
	"log/slog"
	"net/http"
	"regexp"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

// tokenPattern is users.unsubscribe_token: 32 hex characters that find the user, then 32 that
// prove the link is theirs.
var tokenPattern = regexp.MustCompile(`^[0-9a-f]{64}$`)

const selectorLen = 32

// page is the unsubscribe page, in Vietnamese and English. Done is false for the GET, which only
// shows a button: link scanners follow GET links, so a GET must change nothing.
var page = template.Must(template.New("unsubscribe").Parse(`<!DOCTYPE html>
<html lang="vi"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><title>HaryX</title>
<style>body{font:16px/1.5 system-ui,sans-serif;max-width:34rem;margin:4rem auto;padding:0 1.5rem;color:#172435}
button{font:inherit;padding:.6rem 1.2rem;border:1px solid #172435;background:#172435;color:#fff;cursor:pointer}</style></head>
<body><h1>HaryX</h1>
{{if .Done}}<p>Bạn sẽ không nhận thư về phiên bản HaryX mới nữa.</p><p>You will no longer get mail about new HaryX versions.</p>
{{else}}<p>Ngừng nhận thư về phiên bản HaryX mới?</p><p>Stop mail about new HaryX versions?</p>
<form method="post" action="unsubscribe?t={{.Token}}"><button type="submit">Huỷ đăng ký · Unsubscribe</button></form>{{end}}
</body></html>
`))

// Unsubscribe serves /api/v1/mail/unsubscribe?t=TOKEN, the link in every release mail, with no
// sign-in. GET shows a button; POST, which is also RFC 8058's one-click request, withdraws the
// mail_releases consent with source mail. Every token, unknown or malformed, gets the same answer,
// so the endpoint tells nothing about which tokens exist.
func Unsubscribe(pool *pgxpool.Pool) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		token := r.URL.Query().Get("t")
		if !tokenPattern.MatchString(token) {
			token = ""
		}
		done := r.Method == http.MethodPost
		if done && token != "" {
			if err := unsubscribe(r, pool, token); err != nil {
				slog.Error("unsubscribe", "err", err)
				http.Error(w, "HaryX could not save that. Try again later.", http.StatusInternalServerError)
				return
			}
		}
		h := w.Header()
		h.Set("Content-Type", "text/html; charset=utf-8")
		h.Set("Cache-Control", "no-store")
		h.Set("Referrer-Policy", "no-referrer") // the URL holds the token
		h.Set("X-Content-Type-Options", "nosniff")
		h.Set("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'")
		if err := page.Execute(w, struct {
			Done  bool
			Token string
		}{done, token}); err != nil {
			slog.Warn("write unsubscribe page", "err", err)
		}
	})
}

// unsubscribe withdraws mail_releases for the token's user, if the token is one. The users row is
// locked as for any consent change.
func unsubscribe(r *http.Request, pool *pgxpool.Pool, token string) error {
	ctx := r.Context()
	return pgx.BeginFunc(ctx, pool, func(tx pgx.Tx) error {
		var user, stored string
		err := tx.QueryRow(ctx, `select user_id::text, unsubscribe_token from users
			where left(unsubscribe_token, 32) = $1 for no key update`, token[:selectorLen]).Scan(&user, &stored)
		if errors.Is(err, pgx.ErrNoRows) {
			return nil
		}
		if err != nil {
			return err
		}
		if subtle.ConstantTimeCompare([]byte(stored), []byte(token)) != 1 {
			return nil
		}
		granted, version, err := current(ctx, tx, user, MailReleases)
		if err != nil || !granted {
			return err
		}
		return record(ctx, tx, user, MailReleases, "withdraw", version, "mail")
	})
}
