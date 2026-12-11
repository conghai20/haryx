package consent

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

const with = "?with=" + MailReleases

// Release mail is listed only to a client that names it: an older CLI refuses an unknown purpose.
func TestOptInPurposesAreListedOnRequest(t *testing.T) {
	e := newEnv(t)
	e.consents(e.do(cliA, "GET", "/api/v1/consents", nil)) // two, as before
	rec := e.do(cliA, "PUT", "/api/v1/consents/mail_releases"+with, grant("2026-11-01", "windows"))
	var body Consents
	if err := json.Unmarshal(rec.Body.Bytes(), &body); err != nil || len(body.Consents) != 3 ||
		body.Consents[2].Purpose != MailReleases || !body.Consents[2].Granted {
		t.Fatalf("grant with ?with=: %d %s", rec.Code, rec.Body)
	}
	// Without ?with= the answer keeps the old shape, even after the new purpose was granted.
	e.consents(e.do(cliA, "GET", "/api/v1/consents?with=nope,", nil))
	e.consents(e.do(cliA, "DELETE", "/api/v1/consents/mail_releases?source=cli", nil))
	rec = e.do(cliA, "GET", "/api/v1/consents?with=sync,"+MailReleases, nil)
	if err := json.Unmarshal(rec.Body.Bytes(), &body); err != nil || len(body.Consents) != 3 || body.Consents[2].Granted ||
		len(body.Consents[2].History) != 2 {
		t.Fatalf("list with ?with=: %s", rec.Body)
	}
}

type outboxRow struct{ kind, purpose, source string }

func (e *env) outbox(user string) []outboxRow {
	e.t.Helper()
	rows, err := e.pool.Query(context.Background(), `select kind, coalesce(data->>'purpose', ''),
		coalesce(data->>'source', '') from mail_outbox where user_id = $1 and kind <> 'welcome' order by id`, user)
	if err != nil {
		e.t.Fatal(err)
	}
	defer rows.Close()
	var out []outboxRow
	for rows.Next() {
		var r outboxRow
		if err := rows.Scan(&r.kind, &r.purpose, &r.source); err != nil {
			e.t.Fatal(err)
		}
		out = append(out, r)
	}
	return out
}

func TestWithdrawalQueuesAReceipt(t *testing.T) {
	e := newEnv(t)
	e.consents(e.do(cliA, "PUT", "/api/v1/consents/sync", grant("2026-11-01", "macos")))
	e.consents(e.do(webA, "PUT", "/api/v1/consents/machines", grant("2026-11-01", "")))
	if got := e.outbox(userA); len(got) != 0 {
		t.Fatalf("grants queued %v", got)
	}
	e.consents(e.do(cliA, "DELETE", "/api/v1/consents/sync?source=macos", nil))
	e.consents(e.do(webA, "DELETE", "/api/v1/consents/machines", nil))
	// Nothing recorded, nothing mailed: a repeat, and a purpose never granted.
	e.consents(e.do(cliA, "DELETE", "/api/v1/consents/sync?source=macos", nil))
	e.consents(e.do(cliA, "DELETE", "/api/v1/consents/mail_releases?source=cli", nil))
	want := []outboxRow{{"consent_withdrawn", Sync, "macos"}, {"consent_withdrawn", Machines, "web"}}
	if got := e.outbox(userA); len(got) != 2 || got[0] != want[0] || got[1] != want[1] {
		t.Fatalf("receipts %v, want %v", got, want)
	}
	if got := e.outbox(userB); len(got) != 0 {
		t.Fatalf("another user's withdrawal mailed B: %v", got)
	}
}

func (e *env) token(user string) string {
	e.t.Helper()
	var token string
	if err := e.pool.QueryRow(context.Background(), `select unsubscribe_token from users where user_id = $1`, user).Scan(&token); err != nil {
		e.t.Fatal(err)
	}
	return token
}

func (e *env) granted(user, purpose string) bool {
	return e.count(`select count(*) from consents where user_id = $1 and purpose = $2 and granted`, user, purpose) == 1
}

func TestUnsubscribe(t *testing.T) {
	e := newEnv(t)
	h := Unsubscribe(e.pool)
	for _, u := range []string{userA, userB} {
		if err := e.exec(`insert into consents values ($1, 'mail_releases', true, '2026-11-01', now())`, u); err != nil {
			t.Fatal(err)
		}
	}
	tokenA := e.token(userA)
	if tokenA == e.token(userB) || len(tokenA) != 64 {
		t.Fatalf("tokens: %q", tokenA)
	}
	call := func(method, token string) *httptest.ResponseRecorder {
		rec := httptest.NewRecorder()
		h.ServeHTTP(rec, httptest.NewRequest(method, "/api/v1/mail/unsubscribe?t="+token,
			strings.NewReader("List-Unsubscribe=One-Click")))
		return rec
	}

	// GET only shows the button: a link scanner changes nothing.
	rec := call("GET", tokenA)
	if rec.Code != http.StatusOK || !strings.Contains(rec.Body.String(), `action="unsubscribe?t=`+tokenA+`"`) ||
		rec.Header().Get("Referrer-Policy") != "no-referrer" || !e.granted(userA, MailReleases) {
		t.Fatalf("GET: %d %s", rec.Code, rec.Body)
	}
	// A malformed token is not echoed into the page.
	if rec := call("GET", "%22%3E%3Cscript%3E"); strings.Contains(rec.Body.String(), "script") ||
		!strings.Contains(rec.Body.String(), `action="unsubscribe?t="`) {
		t.Fatalf("GET echoed the token: %s", rec.Body)
	}

	// Unknown, malformed and half-right tokens get the very answer a real one gets.
	unknown := call("POST", strings.Repeat("0", 64))
	malformed := call("POST", "nope")
	halfRight := call("POST", tokenA[:32]+strings.Repeat("0", 32))
	if !e.granted(userA, MailReleases) {
		t.Fatal("a wrong token unsubscribed A")
	}
	valid := call("POST", tokenA)
	for _, other := range []*httptest.ResponseRecorder{unknown, malformed, halfRight} {
		if other.Code != valid.Code || other.Body.String() != valid.Body.String() {
			t.Fatalf("answers differ: %d %s vs %d %s", other.Code, other.Body, valid.Code, valid.Body)
		}
	}
	if valid.Code != http.StatusOK || e.granted(userA, MailReleases) || !e.granted(userB, MailReleases) {
		t.Fatalf("POST: %d, A granted %v, B granted %v", valid.Code, e.granted(userA, MailReleases), e.granted(userB, MailReleases))
	}
	if n := e.count(`select count(*) from consent_events where user_id = $1 and purpose = 'mail_releases'
		and action = 'withdraw' and source = 'mail' and version = '2026-11-01'`, userA); n != 1 {
		t.Fatalf("%d withdraw events from mail, want 1", n)
	}
	// Twice is still once, and the page is the confirmation: no receipt mail.
	call("POST", tokenA)
	if n := e.count(`select count(*) from consent_events where user_id = $1`, userA); n != 1 {
		t.Fatalf("%d events after a second click", n)
	}
	if got := e.outbox(userA); len(got) != 0 {
		t.Fatalf("unsubscribing queued %v", got)
	}

	e.pool.Close()
	if rec := call("POST", tokenA); rec.Code != http.StatusInternalServerError {
		t.Fatalf("database gone: %d", rec.Code)
	}
}
