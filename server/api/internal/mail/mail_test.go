package mail

import (
	"context"
	"errors"
	"mime"
	"net/mail"
	"os"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"github.com/conghai20/haryx/server/api/internal/db"
)

const platform = "https://haryx.example/platform/"

func TestRenderEveryKindAndLocale(t *testing.T) {
	at := time.Date(2026, 12, 3, 2, 5, 0, 0, time.UTC) // 09:05 in Vietnam
	f := Facts{Platform: platform, Machine: "Work Mac", OS: "macos", At: at, DeleteOn: at}
	for kind := range messages {
		for _, locale := range []string{"vi", "en", "fr"} {
			m, err := Render(kind, locale, "a@example.com", f)
			if err != nil {
				t.Fatalf("%s.%s: %v", kind, locale, err)
			}
			if m.To != "a@example.com" || m.Subject == "" || !strings.Contains(m.Body, platform) {
				t.Errorf("%s.%s: %+v", kind, locale, m)
			}
			if strings.Contains(m.Body, "<no value>") {
				t.Errorf("%s.%s has an empty field: %s", kind, locale, m.Body)
			}
		}
	}
	m, _ := Render(KindNewSignIn, "en", "a@example.com", f)
	if !strings.Contains(m.Body, `"Work Mac" (macOS)`) || !strings.Contains(m.Body, "09:05 03/12/2026") {
		t.Errorf("new sign-in body: %s", m.Body)
	}
	m, _ = Render(KindNewSignIn, "vi", "a@example.com", Facts{Platform: platform, At: at})
	if !strings.Contains(m.Body, "Một ứng dụng hoặc CLI HaryX mới") {
		t.Errorf("unnamed machine: %s", m.Body)
	}
	if _, err := Render("nope", "en", "a@example.com", f); err == nil {
		t.Error("rendered an unknown kind")
	}
}

func TestCompose(t *testing.T) {
	from := mail.Address{Name: "HaryX", Address: "no-reply@wecoap.com"}
	raw, err := compose(from, Message{To: "a@example.com", Subject: "Có lượt đăng nhập", Body: "Chào bạn,\nmột dòng"}, time.Now())
	if err != nil {
		t.Fatal(err)
	}
	msg, err := mail.ReadMessage(strings.NewReader(string(raw)))
	if err != nil {
		t.Fatal(err)
	}
	subject, _ := new(mime.WordDecoder).DecodeHeader(msg.Header.Get("Subject"))
	if subject != "Có lượt đăng nhập" || msg.Header.Get("To") != "<a@example.com>" ||
		!strings.HasSuffix(msg.Header.Get("Message-ID"), "@wecoap.com>") {
		t.Errorf("headers: %v (subject %q)", msg.Header, subject)
	}
	for _, bad := range []Message{
		{To: "a@example.com\r\nBcc: x@evil.test", Subject: "s"},
		{To: "a@example.com", Subject: "s\nBcc: x@evil.test"},
		{To: "not an address", Subject: "s"},
	} {
		if _, err := compose(from, bad, time.Now()); err == nil {
			t.Errorf("composed %+v", bad)
		} else if strings.Contains(err.Error(), "example.com") {
			t.Errorf("the error names the address: %v", err)
		}
	}
}

func TestSendFailsWithoutServer(t *testing.T) {
	s := &SMTP{Addr: "127.0.0.1:1", Username: "u", Password: "p", From: mail.Address{Address: "no-reply@wecoap.com"}}
	if err := s.Send(context.Background(), Message{To: "an@example.com", Subject: "s", Body: "b"}); err == nil {
		t.Fatal("sent with nothing listening")
	}
}

func TestFromEnv(t *testing.T) {
	t.Setenv("HARYX_SMTP_HOST", "")
	if s, err := FromEnv(); s != nil || err != nil {
		t.Fatalf("no host: %v %v", s, err)
	}
	t.Setenv("HARYX_SMTP_HOST", "mail.example")
	t.Setenv("HARYX_SMTP_USER", "")
	if _, err := FromEnv(); err == nil {
		t.Error("host without credentials accepted")
	}
	t.Setenv("HARYX_SMTP_USER", "u")
	t.Setenv("HARYX_SMTP_PASSWORD", "p")
	t.Setenv("HARYX_SMTP_PORT", "x")
	if _, err := FromEnv(); err == nil {
		t.Error("bad port accepted")
	}
	t.Setenv("HARYX_SMTP_PORT", "")
	s, err := FromEnv()
	if err != nil || s.Addr != "mail.example:587" || s.From.Address != "no-reply@wecoap.com" {
		t.Fatalf("defaults: %+v %v", s, err)
	}
	t.Setenv("HARYX_MAIL_FROM", "not an address")
	if _, err := FromEnv(); err == nil {
		t.Error("bad from accepted")
	}
}

// fakeSender records what it is asked to send, and fails while failing is set.
type fakeSender struct {
	sent    []Message
	failing bool
}

func (f *fakeSender) Send(_ context.Context, m Message) error {
	if f.failing {
		return errors.New("smtp down")
	}
	f.sent = append(f.sent, m)
	return nil
}

func testPool(t *testing.T) *pgxpool.Pool {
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
	return pool
}

const userA, userB = "3f0c6a52-6a3e-4d2b-9a57-0b7d1d6f9e21", "0d5e8f8e-1111-4c2b-8a57-0b7d1d6f9e22"

func TestOutbox(t *testing.T) {
	pool := testPool(t)
	ctx := context.Background()
	exec := func(sql string, args ...any) {
		t.Helper()
		if _, err := pool.Exec(ctx, sql, args...); err != nil {
			t.Fatal(err)
		}
	}
	left := func() int {
		var n int
		_ = pool.QueryRow(ctx, `select count(*) from mail_outbox`).Scan(&n)
		return n
	}
	store := db.NewStore(pool)
	if err := store.TouchUser(ctx, db.Visit{UserID: userA, Email: "a@example.com", Locale: "en"}); err != nil {
		t.Fatal(err)
	}
	if err := store.TouchUser(ctx, db.Visit{UserID: userB}); err != nil { // no email
		t.Fatal(err)
	}

	// Mail off: nothing is sent, and nothing is lost until it is stale.
	off := &Outbox{Pool: pool, Platform: platform, Retention: 365 * 24 * time.Hour}
	if err := off.Once(ctx); err != nil || left() != 2 {
		t.Fatalf("mail off: %v, %d left", err, left())
	}

	sender := &fakeSender{}
	o := &Outbox{Pool: pool, Sender: sender, Platform: platform, Retention: 365 * 24 * time.Hour}
	if err := o.Once(ctx); err != nil {
		t.Fatal(err)
	}
	// A's welcome is sent; B's, with no address, is dropped.
	if len(sender.sent) != 1 || sender.sent[0].To != "a@example.com" || sender.sent[0].Subject != "Welcome to HaryX" || left() != 0 {
		t.Fatalf("sent %+v, %d left", sender.sent, left())
	}

	// A new sign-in names the machine its session heartbeats as, read when it is sent.
	exec(`insert into consents (user_id, purpose, granted, version, at) values ($1, 'machines', true, 'v1', now())`, userA)
	exec(`insert into machines (user_id, machine_id, name, os, version, session_id, last_seen_at)
		values ($1, gen_random_uuid(), 'Home PC', 'windows', '1.0.0', 'sid-pc', now())`, userA)
	exec(`insert into mail_outbox (user_id, kind, data) values ($1, 'new_sign_in', jsonb_build_object('sessionId', 'sid-pc', 'at', now()))`, userA)
	// A deletion warning the user's return made moot is dropped unsent.
	exec(`insert into mail_outbox (user_id, kind) values ($1, 'retention_30d')`, userA)
	// A mail not due yet waits.
	exec(`insert into mail_outbox (user_id, kind, send_after) values ($1, 'welcome', now() + interval '1 hour')`, userA)
	sender.sent = nil
	if err := o.Once(ctx); err != nil {
		t.Fatal(err)
	}
	if len(sender.sent) != 1 || !strings.Contains(sender.sent[0].Body, `"Home PC" (Windows)`) || left() != 1 {
		t.Fatalf("sent %+v, %d left", sender.sent, left())
	}

	// A due deletion warning names the date.
	exec(`delete from mail_outbox`)
	exec(`update users set retention_warned = 2, last_seen = '2026-01-10T00:00:00Z' where user_id = $1`, userA)
	exec(`insert into mail_outbox (user_id, kind) values ($1, 'retention_7d')`, userA)
	sender.sent = nil
	if err := o.Once(ctx); err != nil {
		t.Fatal(err)
	}
	if len(sender.sent) != 1 || !strings.Contains(sender.sent[0].Body, "10/01/2027") {
		t.Fatalf("deletion warning: %+v", sender.sent)
	}

	// A failure retries later with backoff, and the last attempt drops the mail.
	exec(`insert into mail_outbox (user_id, kind) values ($1, 'welcome')`, userA)
	sender.failing = true
	if err := o.Once(ctx); err != nil {
		t.Fatal(err)
	}
	var attempts int
	var later bool
	_ = pool.QueryRow(ctx, `select attempts, send_after > now() from mail_outbox`).Scan(&attempts, &later)
	if attempts != 1 || !later {
		t.Fatalf("after a failure: attempts %d, delayed %v", attempts, later)
	}
	exec(`update mail_outbox set attempts = $1, send_after = now()`, maxAttempts-1)
	if err := o.Once(ctx); err != nil || left() != 0 {
		t.Fatalf("last attempt: %v, %d left", err, left())
	}

	// Stale mail goes even with mail off.
	exec(`insert into mail_outbox (user_id, kind, created_at) values ($1, 'welcome', now() - interval '8 days')`, userA)
	if err := off.Once(ctx); err != nil || left() != 0 {
		t.Fatalf("stale: %v, %d left", err, left())
	}

	// Run returns once its context is done.
	stopped, cancel := context.WithCancel(ctx)
	cancel()
	o.Run(stopped)
}
