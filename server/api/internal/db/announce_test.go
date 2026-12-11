package db

import (
	"context"
	"testing"
)

const userC = "7a1b2c3d-2222-4c2b-8a57-0b7d1d6f9e23"

// announceUsers: A has an email and the given consent, B the consent and no email, C an email
// and no consent.
func announceUsers(t *testing.T, purpose, version string) (*Store, func(string) []string) {
	t.Helper()
	pool := testPool(t)
	ctx := context.Background()
	if err := Migrate(ctx, pool); err != nil {
		t.Fatal(err)
	}
	store := NewStore(pool)
	for _, v := range []Visit{{UserID: userA, Email: "a@example.com"}, {UserID: userB}, {UserID: userC, Email: "c@example.com"}} {
		if err := store.TouchUser(ctx, v); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := pool.Exec(ctx, `delete from mail_outbox`); err != nil {
		t.Fatal(err)
	}
	if _, err := pool.Exec(ctx, `insert into consents values ($1, $3, true, $4, now()), ($2, $3, true, $4, now())`,
		userA, userB, purpose, version); err != nil {
		t.Fatal(err)
	}
	return store, func(user string) []string { return mailKinds(t, pool, user) }
}

func TestQueuePolicyNotices(t *testing.T) {
	store, kinds := announceUsers(t, "sync", "2026-11-01")
	ctx := context.Background()
	queue := func(version string) {
		t.Helper()
		if _, err := store.QueuePolicyNotices(ctx, version); err != nil {
			t.Fatal(err)
		}
	}
	// The version they consented to: not news.
	queue("2026-11-01")
	if got := kinds(userA); len(got) != 0 {
		t.Fatalf("same version: %v", got)
	}
	queue("2027-01-01")
	queue("2027-01-01")
	if got := kinds(userA); !equal(got, []string{"policy_changed"}) {
		t.Fatalf("new version: %v", got)
	}
	if len(kinds(userB)) != 0 || len(kinds(userC)) != 0 {
		t.Fatalf("no email or no consent got a notice: %v %v", kinds(userB), kinds(userC))
	}
	// A later version is told once more; a withdrawn consent is not a reason.
	queue("2027-06-01")
	if got := kinds(userA); len(got) != 2 {
		t.Fatalf("second version: %v", got)
	}
	if _, err := store.pool.Exec(ctx, `update consents set granted = false`); err != nil {
		t.Fatal(err)
	}
	queue("2028-01-01")
	if got := kinds(userA); len(got) != 2 {
		t.Fatalf("withdrawn consent noticed: %v", got)
	}
}

func TestQueueReleaseMail(t *testing.T) {
	store, kinds := announceUsers(t, "mail_releases", "2026-11-01")
	ctx := context.Background()
	queue := func(tag string) int64 {
		t.Helper()
		n, err := store.QueueReleaseMail(ctx, tag, "https://github.com/r/"+tag)
		if err != nil {
			t.Fatal(err)
		}
		return n
	}
	if n := queue("v1"); n != 0 {
		t.Fatalf("first run queued %d", n)
	}
	if n := queue("v1"); n != 0 {
		t.Fatalf("same tag queued %d", n)
	}
	if n := queue("v2"); n != 1 || !equal(kinds(userA), []string{"release"}) {
		t.Fatalf("new tag queued %d: %v", n, kinds(userA))
	}
	if len(kinds(userB)) != 0 || len(kinds(userC)) != 0 {
		t.Fatalf("no email or not opted in got release mail: %v %v", kinds(userB), kinds(userC))
	}
}
