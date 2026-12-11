package mail

import (
	"context"
	"net/mail"
	"strings"
	"testing"
	"time"

	"github.com/conghai20/haryx/server/api/internal/db"
)

func TestComposeUnsubscribeHeaders(t *testing.T) {
	from := mail.Address{Name: "HaryX", Address: "no-reply@wecoap.com"}
	read := func(m Message) mail.Header {
		t.Helper()
		raw, err := compose(from, m, time.Now())
		if err != nil {
			t.Fatal(err)
		}
		msg, err := mail.ReadMessage(strings.NewReader(string(raw)))
		if err != nil {
			t.Fatal(err)
		}
		return msg.Header
	}
	h := read(Message{To: "a@example.com", Subject: "s", Body: "b", Unsubscribe: "https://haryx.example/api/v1/mail/unsubscribe?t=ab"})
	if h.Get("List-Unsubscribe") != "<https://haryx.example/api/v1/mail/unsubscribe?t=ab>" ||
		h.Get("List-Unsubscribe-Post") != "List-Unsubscribe=One-Click" {
		t.Fatalf("headers: %v", h)
	}
	if h := read(Message{To: "a@example.com", Subject: "s", Body: "b"}); h.Get("List-Unsubscribe") != "" || h.Get("List-Unsubscribe-Post") != "" {
		t.Fatalf("unsubscribe headers on a mail without a link: %v", h)
	}
	for _, bad := range []string{"https://x/a\r\nBcc: x@evil.test", "https://x/>, <mailto:x@evil.test", "https://x/ a"} {
		if _, err := compose(from, Message{To: "a@example.com", Subject: "s", Unsubscribe: bad}, time.Now()); err == nil {
			t.Errorf("composed with unsubscribe %q", bad)
		}
	}
}

func TestRenderNewKinds(t *testing.T) {
	at := time.Date(2026, 12, 3, 2, 5, 0, 0, time.UTC)
	for _, c := range []struct {
		kind, locale string
		f            Facts
		want         []string
	}{
		{KindConsentWithdrawn, "en", Facts{Purpose: "sync", Source: "macos"}, []string{`"Sync" from the HaryX app on macOS`, "deleted its server copy"}},
		{KindConsentWithdrawn, "vi", Facts{Purpose: "machines", Source: "web"}, []string{`"Hiện máy trên HaryX web" trên HaryX web`, "danh sách máy"}},
		{KindConsentWithdrawn, "en", Facts{Purpose: "mail_releases", Source: "cli"}, []string{`"Release mail" from the HaryX CLI`, "no longer email you"}},
		{KindSyncReset, "en", Facts{Source: "app"}, []string{"A HaryX app or CLI reset sync"}},
		{KindSyncReset, "en", Facts{Source: "web"}, []string{"HaryX web reset sync"}},
		{KindSyncReset, "vi", Facts{Machine: "Work Mac", OS: "macos"}, []string{`Máy "Work Mac" (macOS) vừa đặt lại`}},
		{KindFirstUpload, "en", Facts{}, []string{"A HaryX app or CLI just uploaded", "09:05 03/12/2026"}},
		{KindPolicyChanged, "en", Facts{Version: "2027-01-01"}, []string{"(version 2027-01-01)", PolicyURL}},
		{KindRelease, "vi", Facts{Tag: "v0.3.16", ReleaseURL: "https://github.com/x", Unsubscribe: "https://u/x"}, []string{"HaryX v0.3.16", "https://github.com/x", "https://u/x"}},
		{KindRelease, "en", Facts{Tag: "v0.3.16", Unsubscribe: "https://u/x"}, []string{"HaryX v0.3.16 is out.\n"}},
	} {
		c.f.Platform, c.f.At = platform, at
		m, err := Render(c.kind, c.locale, "a@example.com", c.f)
		if err != nil {
			t.Fatalf("%s.%s: %v", c.kind, c.locale, err)
		}
		for _, w := range c.want {
			if !strings.Contains(m.Body, w) {
				t.Errorf("%s.%s lacks %q:\n%s", c.kind, c.locale, w, m.Body)
			}
		}
	}
}

func TestOutboxNewKinds(t *testing.T) {
	pool := testPool(t)
	ctx := context.Background()
	exec := func(sql string, args ...any) {
		t.Helper()
		if _, err := pool.Exec(ctx, sql, args...); err != nil {
			t.Fatal(err)
		}
	}
	if err := db.NewStore(pool).TouchUser(ctx, db.Visit{UserID: userA, Email: "a@example.com", Locale: "en"}); err != nil {
		t.Fatal(err)
	}
	var token string
	_ = pool.QueryRow(ctx, `select unsubscribe_token from users`).Scan(&token)
	sender := &fakeSender{}
	o := &Outbox{Pool: pool, Sender: sender, Platform: platform, API: "https://haryx.example/api/v1/", Retention: time.Hour}
	send := func() []Message {
		t.Helper()
		sender.sent = nil
		if err := o.Once(ctx); err != nil {
			t.Fatal(err)
		}
		return sender.sent
	}
	send() // the welcome

	// A first upload and a reset name the session's machine, read when they are sent.
	exec(`insert into consents (user_id, purpose, granted, version, at) values ($1, 'machines', true, 'v1', now())`, userA)
	exec(`insert into machines (user_id, machine_id, name, os, version, session_id, last_seen_at)
		values ($1, gen_random_uuid(), 'Home PC', 'windows', '1.0.0', 'sid-pc', now())`, userA)
	exec(`insert into mail_outbox (user_id, kind, data) values ($1, 'first_upload', jsonb_build_object('sessionId', 'sid-pc', 'at', now())),
		($1, 'sync_reset', jsonb_build_object('sessionId', 'sid-pc', 'source', 'app', 'at', now())),
		($1, 'consent_withdrawn', jsonb_build_object('purpose', 'sync', 'source', 'windows', 'at', now()))`, userA)
	sent := send()
	if len(sent) != 3 || !strings.Contains(sent[0].Body, `"Home PC" (Windows) just uploaded`) ||
		!strings.Contains(sent[1].Body, `"Home PC" (Windows) reset sync`) || !strings.Contains(sent[2].Body, `"Sync" from the HaryX app on Windows`) {
		t.Fatalf("sent %+v", sent)
	}
	for _, m := range sent {
		if m.Unsubscribe != "" {
			t.Fatalf("account mail with an unsubscribe link: %+v", m)
		}
	}

	// Release mail goes only while the consent is granted, with the user's own link.
	exec(`insert into mail_outbox (user_id, kind, data) values ($1, 'release', '{"tag": "v0.3.16", "url": "https://github.com/r"}')`, userA)
	if sent := send(); len(sent) != 0 {
		t.Fatalf("release mail without the consent: %+v", sent)
	}
	exec(`insert into consents (user_id, purpose, granted, version, at) values ($1, 'mail_releases', true, 'v1', now())`, userA)
	exec(`insert into mail_outbox (user_id, kind, data) values ($1, 'release', '{"tag": "v0.3.16", "url": "https://github.com/r"}')`, userA)
	sent = send()
	link := "https://haryx.example/api/v1/mail/unsubscribe?t=" + token
	if len(sent) != 1 || sent[0].Unsubscribe != link || !strings.Contains(sent[0].Body, link) || !strings.Contains(sent[0].Body, "v0.3.16") {
		t.Fatalf("release mail %+v", sent)
	}
}
