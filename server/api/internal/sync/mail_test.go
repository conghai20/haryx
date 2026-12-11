package sync

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/conghai20/haryx/server/api/internal/auth"
)

// as sends a request as user A from a session and client.
func (e *env) as(session, client, method, path, body string, headers ...string) *httptest.ResponseRecorder {
	req := httptest.NewRequest(method, path, strings.NewReader(body))
	for i := 0; i+1 < len(headers); i += 2 {
		req.Header.Set(headers[i], headers[i+1])
	}
	req = req.WithContext(auth.WithUser(req.Context(), auth.User{ID: userA, SessionID: session, Client: client}))
	rec := httptest.NewRecorder()
	e.h.ServeHTTP(rec, req)
	return rec
}

// mail is A's queued mail of kind: the session each names, and whether it is held back.
func (e *env) mail(kind string) (sessions []string, delayed []bool) {
	e.t.Helper()
	rows, err := e.pool.Query(context.Background(), `select coalesce(data->>'sessionId', ''),
		send_after > now() + interval '1 minute' from mail_outbox where user_id = $1 and kind = $2 order by id`, userA, kind)
	if err != nil {
		e.t.Fatal(err)
	}
	defer rows.Close()
	for rows.Next() {
		var s string
		var d bool
		if err := rows.Scan(&s, &d); err != nil {
			e.t.Fatal(err)
		}
		sessions, delayed = append(sessions, s), append(delayed, d)
	}
	return sessions, delayed
}

func TestFirstUploadOfASession(t *testing.T) {
	e := newEnv(t)
	for _, s := range []string{"s1", "s2", "s3", "s4"} {
		if _, err := e.pool.Exec(context.Background(), `insert into seen_sessions (session_id, user_id) values ($1, $2)`, s, userA); err != nil {
			t.Fatal(err)
		}
	}
	const cli = "haryx-cli"
	// The user's first uploading session is not news, nor is its second upload.
	e.expect(e.as("s1", cli, "POST", "/api/v1/sync/rows", `{"kind": "settings", "body": "eA=="}`), http.StatusCreated, "")
	e.expect(e.as("s1", cli, "PUT", "/api/v1/profiles/ab", "x"), http.StatusOK, "")
	if got, _ := e.mail("first_upload"); len(got) != 0 {
		t.Fatalf("first session queued %v", got)
	}
	// Another session's first upload is, through each of the three upload routes; once each.
	e.expect(e.as("s2", cli, "PUT", "/api/v1/profiles/cd", "x"), http.StatusOK, "")
	e.expect(e.as("s2", cli, "PUT", "/api/v1/profiles/cd", "y"), http.StatusOK, "")
	e.expect(e.as("s3", cli, "PUT", "/api/v1/sync/rows/settings/", `{"body": "eQ=="}`, "If-Match", "1"), http.StatusOK, "")
	e.expect(e.as("s4", cli, "POST", "/api/v1/sync/rows", `{"kind": "usage", "key": "ab", "body": "eA=="}`), http.StatusCreated, "")
	got, delayed := e.mail("first_upload")
	if strings.Join(got, ",") != "s2,s3,s4" || !delayed[0] {
		t.Fatalf("first uploads %v, delayed %v", got, delayed)
	}
	// An upload that writes nothing, and a session HaryX never saw (the web's), mail nothing.
	if _, err := e.pool.Exec(context.Background(), `insert into seen_sessions (session_id, user_id) values ('s5', $1)`, userA); err != nil {
		t.Fatal(err)
	}
	e.expect(e.as("s5", cli, "PUT", "/api/v1/sync/rows/settings/", `{"body": "eQ=="}`, "If-Match", "1"), http.StatusPreconditionFailed, "version_mismatch")
	e.expect(e.as("web", "haryx-platform", "PUT", "/api/v1/profiles/ef", "x"), http.StatusOK, "")
	if got, _ := e.mail("first_upload"); len(got) != 3 {
		t.Fatalf("after a failed update and a web upload: %v", got)
	}
	var marked bool
	_ = e.pool.QueryRow(context.Background(), `select first_upload_at is not null from seen_sessions where session_id = 's5'`).Scan(&marked)
	if marked {
		t.Fatal("a failed update marked the session")
	}
}

func TestResetQueuesAReceipt(t *testing.T) {
	e := newEnv(t)
	e.expect(e.as("s1", "haryx-cli", "POST", "/api/v1/sync/rows", `{"kind": "settings", "body": "eA=="}`), http.StatusCreated, "")
	e.expect(e.as("s1", "haryx-cli", "DELETE", "/api/v1/sync/rows", ""), http.StatusNoContent, "")
	// Nothing left to delete: no second receipt.
	e.expect(e.as("s1", "haryx-cli", "DELETE", "/api/v1/sync/rows", ""), http.StatusNoContent, "")
	e.expect(e.as("w", "haryx-platform", "POST", "/api/v1/sync/rows", `{"kind": "settings", "body": "eA=="}`), http.StatusCreated, "")
	e.expect(e.as("w", "haryx-platform", "DELETE", "/api/v1/sync/rows", ""), http.StatusNoContent, "")
	rows, err := e.pool.Query(context.Background(), `select data->>'sessionId', data->>'source' from mail_outbox
		where user_id = $1 and kind = 'sync_reset' order by id`, userA)
	if err != nil {
		t.Fatal(err)
	}
	defer rows.Close()
	var got []string
	for rows.Next() {
		var s, src string
		_ = rows.Scan(&s, &src)
		got = append(got, s+"/"+src)
	}
	if strings.Join(got, ",") != "s1/app,w/web" {
		t.Fatalf("reset receipts %v", got)
	}
	var n int
	_ = e.pool.QueryRow(context.Background(), `select count(*) from mail_outbox where user_id = $1 and kind = 'sync_reset'`, userB).Scan(&n)
	if n != 0 {
		t.Fatalf("A's reset mailed B: %d", n)
	}
}
