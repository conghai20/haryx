package db

import (
	"context"
	"testing"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"
)

func mailKinds(t *testing.T, pool *pgxpool.Pool, user string) []string {
	t.Helper()
	rows, err := pool.Query(context.Background(), `select kind from mail_outbox where user_id = $1 order by id`, user)
	if err != nil {
		t.Fatal(err)
	}
	defer rows.Close()
	kinds := []string{}
	for rows.Next() {
		var k string
		if err := rows.Scan(&k); err != nil {
			t.Fatal(err)
		}
		kinds = append(kinds, k)
	}
	return kinds
}

func equal(a, b []string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}

func TestTouchUserQueuesWelcomeAndNewSignIns(t *testing.T) {
	pool := testPool(t)
	ctx := context.Background()
	if err := Migrate(ctx, pool); err != nil {
		t.Fatal(err)
	}
	store := NewStore(pool)
	touch := func(v Visit) {
		t.Helper()
		if err := store.TouchUser(ctx, v); err != nil {
			t.Fatal(err)
		}
	}
	mac := Visit{UserID: userA, SessionID: "sid-mac", Email: "a@example.com", Locale: "en", IsMachine: true}

	// The first request: the welcome only, even though it is a machine's first session.
	touch(mac)
	if got := mailKinds(t, pool, userA); !equal(got, []string{"welcome"}) {
		t.Fatalf("first request queued %v, want [welcome]", got)
	}
	var email, locale string
	_ = pool.QueryRow(ctx, `select email, locale from users where user_id = $1`, userA).Scan(&email, &locale)
	if email != "a@example.com" || locale != "en" {
		t.Fatalf("users row: %q %q", email, locale)
	}

	// The same session again, and the web's sessions: nothing.
	touch(mac)
	touch(Visit{UserID: userA, SessionID: "sid-web", Email: "a@example.com", Locale: "en"})
	touch(Visit{UserID: userA, SessionID: "sid-web-2", Email: "a@example.com", Locale: "en"})
	if got := mailKinds(t, pool, userA); !equal(got, []string{"welcome"}) {
		t.Fatalf("repeat and web sessions queued %v", got)
	}

	// A second machine: a new sign-in, held back so its first heartbeat can name it.
	touch(Visit{UserID: userA, SessionID: "sid-pc", Email: "a@example.com", Locale: "en", IsMachine: true})
	if got := mailKinds(t, pool, userA); !equal(got, []string{"welcome", "new_sign_in"}) {
		t.Fatalf("second machine queued %v", got)
	}
	var sid string
	var delayed bool
	_ = pool.QueryRow(ctx, `select data->>'sessionId', send_after > now() + interval '1 minute'
		from mail_outbox where kind = 'new_sign_in'`).Scan(&sid, &delayed)
	if sid != "sid-pc" || !delayed {
		t.Fatalf("new sign-in mail: session %q, delayed %v", sid, delayed)
	}

	// A new token with another address and locale updates both; one without a verified email
	// clears it.
	touch(Visit{UserID: userA, SessionID: "sid-pc", Email: "new@example.com", Locale: "vi", IsMachine: true})
	_ = pool.QueryRow(ctx, `select email, locale from users where user_id = $1`, userA).Scan(&email, &locale)
	if email != "new@example.com" || locale != "vi" {
		t.Fatalf("after a new email: %q %q", email, locale)
	}
	touch(Visit{UserID: userA, SessionID: "sid-pc", IsMachine: true})
	var cleared bool
	_ = pool.QueryRow(ctx, `select email is null from users where user_id = $1`, userA).Scan(&cleared)
	if !cleared {
		t.Fatal("a token without a verified email left the old address")
	}

	// A user from before 0006 (a row, no sessions) is not welcomed, and their first machine
	// session is not news.
	if _, err := pool.Exec(ctx, `insert into users (user_id) values ($1)`, userB); err != nil {
		t.Fatal(err)
	}
	touch(Visit{UserID: userB, SessionID: "sid-b", Email: "b@example.com", IsMachine: true})
	if got := mailKinds(t, pool, userB); len(got) != 0 {
		t.Fatalf("existing user queued %v", got)
	}

	// An address the column refuses never reaches it.
	if err := store.TouchUser(ctx, Visit{UserID: userB, Email: "not an address"}); err == nil {
		t.Fatal("users_email_check accepted a bad address")
	}
}

func TestQueueRetentionWarnings(t *testing.T) {
	pool := testPool(t)
	ctx := context.Background()
	if err := Migrate(ctx, pool); err != nil {
		t.Fatal(err)
	}
	store := NewStore(pool)
	const retention = 365 * 24 * time.Hour
	for _, u := range []string{userA, userB} {
		if err := store.TouchUser(ctx, Visit{UserID: u, Email: "x@example.com"}); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := pool.Exec(ctx, `delete from mail_outbox`); err != nil {
		t.Fatal(err)
	}
	queue := func() {
		t.Helper()
		if _, err := store.QueueRetentionWarnings(ctx, retention); err != nil {
			t.Fatal(err)
		}
	}

	// Idle 340 days: the 30-day notice, once.
	setLastSeen(t, pool, userA, "340 days")
	queue()
	queue()
	if got := mailKinds(t, pool, userA); !equal(got, []string{"retention_30d"}) {
		t.Fatalf("340 days idle: %v", got)
	}
	// 360 days: the 7-day one, once.
	setLastSeen(t, pool, userA, "360 days")
	queue()
	queue()
	if got := mailKinds(t, pool, userA); !equal(got, []string{"retention_30d", "retention_7d"}) {
		t.Fatalf("360 days idle: %v", got)
	}
	// First seen at 360 days (the 30-day mark long passed): only the 7-day one.
	setLastSeen(t, pool, userB, "360 days")
	queue()
	if got := mailKinds(t, pool, userB); !equal(got, []string{"retention_7d"}) {
		t.Fatalf("straight to 7 days: %v", got)
	}

	// Coming back clears the warnings, so a later idle stretch warns again.
	if err := store.TouchUser(ctx, Visit{UserID: userA, Email: "x@example.com"}); err != nil {
		t.Fatal(err)
	}
	var warned int
	_ = pool.QueryRow(ctx, `select retention_warned from users where user_id = $1`, userA).Scan(&warned)
	if warned != 0 {
		t.Fatalf("retention_warned after a visit: %d", warned)
	}
	// No email, no warning.
	if _, err := pool.Exec(ctx, `delete from mail_outbox; update users set email = null`); err != nil {
		t.Fatal(err)
	}
	setLastSeen(t, pool, userA, "360 days")
	queue()
	if got := mailKinds(t, pool, userA); len(got) != 0 {
		t.Fatalf("warned a user with no email: %v", got)
	}
}
