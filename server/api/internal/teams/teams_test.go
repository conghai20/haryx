package teams

import (
	"context"
	"fmt"
	"net/http"
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/db"
)

const otherID = "eeeeeeee-0000-4000-8000-000000000009"

// TestPermissions runs every route of the Contract as a non-member (D), a pending member (C), a
// member (B) and an admin (A). Denied callers get not_member (404) or not_admin (403) and change
// nothing; allowed ones get past the check (any answer but those).
func TestPermissions(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	e.join(userA, team, userB, true)
	e.join(userA, team, userC, false)
	e.expect(e.do(userA, "PUT", "/api/v1/teams/"+team+"/keys", map[string]any{"epoch": 1, "wrapped": map[string]string{userA: b64}}), http.StatusNoContent, "")
	share := "5a5a5a5a-0000-4000-8000-000000000001"
	e.expect(e.do(userA, "PUT", "/api/v1/teams/"+team+"/shares/"+share+"/"+userB, map[string]string{"scope": "all", "body": b64}), http.StatusOK, "")
	p := "/api/v1/teams/" + team

	type route struct {
		method, path string
		body         any
		admin        bool // else any active member
		headers      []string
	}
	routes := []route{
		{"GET", p, nil, false, nil},
		{"PATCH", p, map[string]string{"name": "Renamed"}, true, nil},
		{"POST", p + "/invites", map[string]any{}, true, nil},
		{"DELETE", p + "/invites/" + otherID, nil, true, nil},
		{"POST", p + "/members/" + otherID + "/approve", nil, true, nil},
		{"PATCH", p + "/members/" + userB, map[string]string{"role": "member"}, true, nil},
		{"DELETE", p + "/members/" + otherID, nil, true, nil},
		{"GET", p + "/shares", nil, false, nil},
		{"PUT", p + "/shares/" + share + "/" + userA, map[string]string{"scope": "members", "body": b64}, true, nil},
		{"DELETE", p + "/shares/" + otherID, nil, true, nil},
		{"DELETE", p + "/shares/" + otherID + "/" + userB, nil, true, nil},
		{"GET", p + "/share-labels", nil, false, nil},
		{"PUT", p + "/share-labels/" + share, map[string]any{"label": b64, "epoch": 1}, true, nil},
		{"GET", p + "/keys/me", nil, false, nil},
		{"PUT", p + "/keys", map[string]any{"epoch": 1, "wrapped": map[string]string{userA: b64}}, true, nil},
		{"GET", p + "/rows?kind=usage", nil, false, nil},
		{"POST", p + "/rows", map[string]string{"kind": "usage", "key": "", "body": "x"}, false, nil},
		{"PUT", p + "/rows/usage/", map[string]string{"body": "y"}, false, []string{"If-Match", "1"}},
		{"DELETE", p + "/rows/usage/ff", nil, false, nil},
		{"DELETE", p, nil, true, nil}, // last: the admin deletes the team
	}
	snapshot := func() string {
		var s string
		err := e.pool.QueryRow(context.Background(), `select concat_ws('|',
			(select string_agg(name || epoch, ',') from teams),
			(select string_agg(user_id::text || role || status, ',' order by user_id) from team_members),
			(select count(*) from team_invites), (select string_agg(scope || version, ',') from team_shares),
			(select count(*) from team_keys), (select count(*) from team_rows),
			(select string_agg(epoch || ':' || version, ',') from team_share_labels))`).Scan(&s)
		if err != nil {
			t.Fatal(err)
		}
		return s
	}
	for _, r := range routes {
		for _, c := range []struct {
			user    string
			allowed bool
			status  int
			code    string
		}{
			{userD, false, http.StatusNotFound, "not_member"},
			{userC, false, http.StatusNotFound, "not_member"},
			{userB, !r.admin, http.StatusForbidden, "not_admin"},
			{userA, true, 0, ""},
		} {
			name := fmt.Sprintf("%s %s as %s", r.method, strings.TrimPrefix(r.path, p), c.user[:1])
			before := snapshot()
			rec := e.do(c.user, r.method, r.path, r.body, r.headers...)
			if !c.allowed {
				status, code := c.status, c.code
				if c.user != userB {
					status, code = http.StatusNotFound, "not_member"
				}
				if rec.Code != status || !strings.Contains(rec.Body.String(), `"`+code+`"`) {
					t.Errorf("%s: %d %s, want %d %s", name, rec.Code, rec.Body, status, code)
				}
				if after := snapshot(); after != before {
					t.Errorf("%s changed data: %s -> %s", name, before, after)
				}
				continue
			}
			body := rec.Body.String()
			if rec.Code >= 500 || strings.Contains(body, `"not_member"`) || strings.Contains(body, `"not_admin"`) {
				t.Errorf("%s: %d %s, want it allowed", name, rec.Code, body)
			}
		}
	}
	if n := e.count(`select count(*) from teams`); n != 0 {
		t.Errorf("%d teams after the admin deleted it", n)
	}
}

func TestMalformedIDsAndNoCaller(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	e.expect(e.do(userA, "GET", "/api/v1/teams/not-a-uuid", nil), http.StatusNotFound, "not_member")
	e.expect(e.do(userA, "POST", "/api/v1/teams/"+team+"/members/x/approve", nil), http.StatusNotFound, "not_found")
	e.expect(e.do(userA, "PUT", "/api/v1/teams/"+team+"/shares/x/"+userA, map[string]string{"scope": "all", "body": b64}), http.StatusNotFound, "not_found")
	e.expect(e.do(userA, "PUT", "/api/v1/teams/"+team+"/share-labels/x", map[string]any{"label": b64, "epoch": 1}), http.StatusNotFound, "not_found")
	e.expect(e.do(userA, "PUT", "/api/v1/teams/"+team+"/share-labels/"+otherID, "{"), http.StatusBadRequest, "invalid_json")
	e.expect(e.do(userA, "GET", "/api/v1/teams/"+team+"/elsewhere", nil), http.StatusNotFound, "not_found")
	e.expect(e.do("", "GET", "/api/v1/teams", nil), http.StatusUnauthorized, "unauthorized")
	e.expect(e.do(userA, "POST", "/api/v1/teams", "{"), http.StatusBadRequest, "invalid_json")
}

func TestSyncConsentGatesTeams(t *testing.T) {
	e := newEnv(t)
	if _, err := e.pool.Exec(context.Background(), `delete from consents where user_id = $1`, userD); err != nil {
		t.Fatal(err)
	}
	e.expect(e.do(userD, "GET", "/api/v1/teams", nil), http.StatusForbidden, "consent_required")
	e.expect(e.do(userD, "PUT", "/api/v1/me/recipient", Recipient{Recipient: recipientOf(userD, 1), Fingerprint: Fingerprint(recipientOf(userD, 1))}), http.StatusForbidden, "consent_required")
}

func TestCreateListAndShow(t *testing.T) {
	e := newEnv(t)
	e.expect(e.do(userA, "POST", "/api/v1/teams", map[string]string{"name": " ", "label": "a"}), http.StatusBadRequest, "invalid_name")
	e.expect(e.do(userA, "POST", "/api/v1/teams", map[string]string{"name": "T", "label": "a\x07"}), http.StatusBadRequest, "invalid_label")
	e.expect(e.do(userA, "POST", "/api/v1/teams", map[string]string{"name": strings.Repeat("n", 65), "label": "a"}), http.StatusBadRequest, "invalid_name")

	list := decode[map[string]any](t, e.do(userA, "GET", "/api/v1/teams", nil))
	if fmt.Sprint(list["teams"]) != "[]" || fmt.Sprint(list["invites"]) != "[]" {
		t.Fatalf("empty list: %v", list)
	}
	rec := e.do(userA, "POST", "/api/v1/teams", map[string]string{"name": " Acme ", "label": "Hai"})
	e.expect(rec, http.StatusCreated, "")
	d := decode[Detail](t, rec)
	if d.Name != "Acme" || d.Role != "admin" || d.Epoch != 0 || len(d.Members) != 1 || d.Members[0].Label != "Hai" ||
		d.Members[0].Status != "active" || *d.Members[0].Fingerprint != Fingerprint(recipientOf(userA, 0)) || d.Members[0].HasKey {
		t.Fatalf("created %+v", d)
	}
	e.join(userA, d.TeamID, userB, false)

	got := decode[List](t, e.do(userB, "GET", "/api/v1/teams", nil))
	if len(got.Teams) != 1 || got.Teams[0] != (Summary{TeamID: d.TeamID, Name: "Acme", Role: "member", Status: "pending", Epoch: 0, MemberCount: 2}) {
		t.Fatalf("B's list %+v", got)
	}
	// Admins see invites (without codes); members do not.
	e.codeInvite(userA, d.TeamID, map[string]any{})
	e.expect(e.do(userA, "POST", "/api/v1/teams/"+d.TeamID+"/members/"+userB+"/approve", nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "POST", "/api/v1/teams/"+d.TeamID+"/members/"+userB+"/approve", nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "POST", "/api/v1/teams/"+d.TeamID+"/members/"+userD+"/approve", nil), http.StatusNotFound, "not_found")
	asAdmin := e.do(userA, "GET", "/api/v1/teams/"+d.TeamID, nil)
	if a := decode[Detail](t, asAdmin); len(a.Invites) != 1 || len(a.Members) != 2 || strings.Contains(asAdmin.Body.String(), `"code"`) {
		t.Fatalf("admin's view %s", asAdmin.Body)
	}
	if m := e.do(userB, "GET", "/api/v1/teams/"+d.TeamID, nil); strings.Contains(m.Body.String(), `"invites"`) {
		t.Fatalf("member sees invites: %s", m.Body)
	}
	e.expect(e.do(userA, "PATCH", "/api/v1/teams/"+d.TeamID, map[string]string{"name": "New"}), http.StatusNoContent, "")
	e.expect(e.do(userA, "PATCH", "/api/v1/teams/"+d.TeamID, map[string]string{"name": ""}), http.StatusBadRequest, "invalid_name")
	if got := decode[Detail](t, e.do(userB, "GET", "/api/v1/teams/"+d.TeamID, nil)); got.Name != "New" || got.Role != "member" {
		t.Fatalf("after rename %+v", got)
	}
}

func TestTeamAndMemberCaps(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	for i := range 5 {
		e.createTeam(userA, fmt.Sprintf("T%d", i))
	}
	e.expect(e.do(userA, "POST", "/api/v1/teams", map[string]string{"name": "T5", "label": "a"}), http.StatusUnprocessableEntity, "limit")

	// A team holds 20 members, pending ones counted.
	team := e.createTeam(userB, "Big")
	inv := e.codeInvite(userB, team, map[string]any{"maxUses": 50})
	store := db.NewStore(e.pool)
	for i := range 20 {
		u := fmt.Sprintf("0000%04d-0000-4000-8000-000000000000", i)
		if err := store.TouchUser(ctx, db.Visit{UserID: u}); err != nil {
			t.Fatal(err)
		}
		if _, err := e.pool.Exec(ctx, `insert into consents values ($1, 'sync', true, 'test', now())`, u); err != nil {
			t.Fatal(err)
		}
		if _, err := e.pool.Exec(ctx, `insert into user_recipients values ($1, $2, $3, now())`, u, recipientOf(u, 0), Fingerprint(recipientOf(u, 0))); err != nil {
			t.Fatal(err)
		}
		callers[u] = auth.User{ID: u}
		t.Cleanup(func() { delete(callers, u) })
		rec := e.do(u, "POST", "/api/v1/teams/join", map[string]string{"code": *inv.Code, "label": "m"})
		if i < 19 {
			e.expect(rec, http.StatusOK, "")
		} else {
			e.expect(rec, http.StatusUnprocessableEntity, "limit")
		}
	}
	if n := e.count(`select count(*) from team_members where team_id = $1`, team); n != 20 {
		t.Fatalf("%d members", n)
	}
	// A at 5 teams cannot join a sixth.
	inv = e.codeInvite(userB, e.createTeam(userB, "Other"), map[string]any{})
	e.expect(e.do(userA, "POST", "/api/v1/teams/join", map[string]string{"code": *inv.Code, "label": "a"}), http.StatusUnprocessableEntity, "limit")
}

func TestCodeInvites(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team + "/invites"
	for _, body := range []map[string]any{
		{"expiresInDays": 0}, {"expiresInDays": 31}, {"maxUses": 0}, {"maxUses": 51},
	} {
		rec := e.do(userA, "POST", p, body)
		if rec.Code != http.StatusBadRequest {
			t.Errorf("%v: %d %s", body, rec.Code, rec.Body)
		}
	}
	e.expect(e.do(userA, "POST", p, map[string]any{"email": "not an email"}), http.StatusBadRequest, "invalid_email")
	e.expect(e.do(userA, "POST", p, map[string]any{"email": "x@example.com", "maxUses": 2}), http.StatusBadRequest, "invalid_max_uses")

	inv := e.codeInvite(userA, team, map[string]any{})
	if !regexp.MustCompile(`^[a-z2-7]{26}$`).MatchString(*inv.Code) || inv.Link != "https://haryx.wecoap.com/platform/join/"+*inv.Code ||
		inv.MaxUses != 10 || inv.Uses != 0 || inv.Email != nil || inv.Emailed {
		t.Fatalf("invite %+v", inv)
	}
	if left := time.Until(inv.ExpiresAt); left < 7*24*time.Hour-time.Minute || left > 7*24*time.Hour+time.Minute {
		t.Fatalf("expires in %v, want 7 days", left)
	}
	if n := e.count(`select count(*) from team_invites where code_hash = $1`, codeHash(*inv.Code)); n != 1 {
		t.Fatal("the code's hash is not stored")
	}
	if n := e.count(`select count(*) from team_invites t where t::text like '%' || $1 || '%'`, *inv.Code); n != 0 {
		t.Fatal("the code itself is stored")
	}

	joinAs := func(user, code string, status int, errCode string) {
		t.Helper()
		e.expect(e.do(user, "POST", "/api/v1/teams/join", map[string]string{"code": code, "label": "L"}), status, errCode)
	}
	joinAs(userB, "nonsense", http.StatusNotFound, "invite_invalid")
	e.expect(e.do(userB, "POST", "/api/v1/teams/join", map[string]string{"code": *inv.Code, "label": ""}), http.StatusBadRequest, "invalid_label")
	e.expect(e.do(userB, "POST", "/api/v1/teams/join", map[string]string{"label": "L"}), http.StatusNotFound, "invite_invalid")
	rec := e.do(userB, "POST", "/api/v1/teams/join", map[string]string{"code": strings.ToUpper(*inv.Code), "label": "L"})
	e.expect(rec, http.StatusOK, "")
	if got := decode[JoinResult](t, rec); got != (JoinResult{TeamID: team, Name: "Team", Status: "pending"}) {
		t.Fatalf("join %+v", got)
	}
	joinAs(userB, *inv.Code, http.StatusConflict, "already_member")

	// no_recipient: joining needs a published recipient.
	if _, err := e.pool.Exec(ctx, `delete from user_recipients where user_id = $1`, userD); err != nil {
		t.Fatal(err)
	}
	joinAs(userD, *inv.Code, http.StatusConflict, "no_recipient")
	e.setRecipient(userD, 0)

	// Use count: a one-use invite takes one join.
	one := e.codeInvite(userA, team, map[string]any{"maxUses": 1})
	joinAs(userC, *one.Code, http.StatusOK, "")
	joinAs(userD, *one.Code, http.StatusNotFound, "invite_invalid")

	// Expiry.
	if _, err := e.pool.Exec(ctx, `update team_invites set expires_at = now() - interval '1 second' where invite_id = $1`, inv.InviteID); err != nil {
		t.Fatal(err)
	}
	joinAs(userD, *inv.Code, http.StatusNotFound, "invite_invalid")

	// Revoke.
	open := e.codeInvite(userA, team, map[string]any{"expiresInDays": 30, "maxUses": 50})
	e.expect(e.do(userA, "DELETE", p+"/"+open.InviteID, nil), http.StatusNoContent, "")
	joinAs(userD, *open.Code, http.StatusNotFound, "invite_invalid")
	if d := decode[Detail](t, e.do(userA, "GET", "/api/v1/teams/"+team, nil)); len(d.Invites) != 0 {
		t.Fatalf("closed invites still listed: %+v", d.Invites)
	}
}

func TestInviteDailyCap(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	for range 20 {
		e.codeInvite(userA, team, map[string]any{})
	}
	e.expect(e.do(userA, "POST", "/api/v1/teams/"+team+"/invites", map[string]any{}), http.StatusTooManyRequests, "invite_limit")
}

func TestEmailInvites(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	team := e.createTeam(userA, "Acme")
	rec := e.do(userA, "POST", "/api/v1/teams/"+team+"/invites", map[string]any{"email": "bee@example.com"})
	e.expect(rec, http.StatusCreated, "")
	inv := decode[NewInvite](t, rec)
	if inv.Code != nil || inv.Link != "https://haryx.wecoap.com/platform/join?invite="+inv.InviteID || inv.MaxUses != 1 ||
		inv.Email == nil || *inv.Email != "bee@example.com" || !inv.Emailed {
		t.Fatalf("email invite %+v", inv)
	}
	if len(e.mail.sent) != 1 {
		t.Fatalf("sent %d mails", len(e.mail.sent))
	}
	m := e.mail.sent[0]
	if m.To != "bee@example.com" || !strings.Contains(m.Subject, "Acme") || !strings.Contains(m.Body, inv.Link) ||
		!strings.Contains(m.Body, "label-a") || !strings.Contains(m.Body, "Acme") {
		t.Fatalf("mail %+v", m)
	}

	// Listed to the verified address only (B: Bee@Example.com, verified; C: same, unverified).
	if l := decode[List](t, e.do(userB, "GET", "/api/v1/teams", nil)); len(l.Invites) != 1 ||
		l.Invites[0] != (OpenInvite{InviteID: inv.InviteID, TeamID: team, TeamName: "Acme", InvitedBy: "label-a", ExpiresAt: l.Invites[0].ExpiresAt}) {
		t.Fatalf("B's invites %+v", l.Invites)
	}
	for _, u := range []string{userC, userD} {
		if l := decode[List](t, e.do(u, "GET", "/api/v1/teams", nil)); len(l.Invites) != 0 {
			t.Fatalf("%s sees %+v", u, l.Invites)
		}
		e.expect(e.do(u, "POST", "/api/v1/teams/join", map[string]string{"inviteId": inv.InviteID, "label": "x"}), http.StatusNotFound, "invite_invalid")
	}
	e.expect(e.do(userB, "POST", "/api/v1/teams/join", map[string]string{"inviteId": "nope", "label": "x"}), http.StatusNotFound, "invite_invalid")
	e.expect(e.do(userB, "POST", "/api/v1/teams/join", map[string]string{"inviteId": inv.InviteID, "label": "Bee"}), http.StatusOK, "")
	if n := e.count(`select count(*) from team_invites where email is not null`); n != 0 {
		t.Fatal("the email is kept after the invite was accepted")
	}
	if l := decode[List](t, e.do(userB, "GET", "/api/v1/teams", nil)); len(l.Invites) != 0 || len(l.Teams) != 1 {
		t.Fatalf("after joining %+v", l)
	}

	// Revoke clears the email; the sweep clears expired ones.
	r2 := decode[NewInvite](t, e.do(userA, "POST", "/api/v1/teams/"+team+"/invites", map[string]any{"email": "d@example.com"}))
	r3 := decode[NewInvite](t, e.do(userA, "POST", "/api/v1/teams/"+team+"/invites", map[string]any{"email": "d@example.com"}))
	e.expect(e.do(userA, "DELETE", "/api/v1/teams/"+team+"/invites/"+r2.InviteID, nil), http.StatusNoContent, "")
	if n := e.count(`select count(*) from team_invites where invite_id = $1 and email is null`, r2.InviteID); n != 1 {
		t.Fatal("revoke kept the email")
	}
	if _, err := e.pool.Exec(ctx, `update team_invites set expires_at = now() - interval '1 second' where invite_id = $1`, r3.InviteID); err != nil {
		t.Fatal(err)
	}
	if n, err := db.NewStore(e.pool).ClearInviteEmails(ctx); err != nil || n != 1 {
		t.Fatalf("sweep cleared %d: %v", n, err)
	}
	if n := e.count(`select count(*) from team_invites where email is not null`); n != 0 {
		t.Fatal("expired email kept")
	}

	// Mail off, or failing: emailed false, the invite still made.
	e.h = Routes(e.pool, nil)
	if inv := decode[NewInvite](t, e.do(userA, "POST", "/api/v1/teams/"+team+"/invites", map[string]any{"email": "z@example.com"})); inv.Emailed || inv.InviteID == "" {
		t.Fatalf("no mail: %+v", inv)
	}
	e.mail.err = fmt.Errorf("smtp down")
	e.h = Routes(e.pool, e.mail)
	if inv := decode[NewInvite](t, e.do(userA, "POST", "/api/v1/teams/"+team+"/invites", map[string]any{"email": "z@example.com"})); inv.Emailed {
		t.Fatalf("failed mail: %+v", inv)
	}
}

func TestLastAdmin(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team + "/members/"
	e.join(userA, team, userB, true)
	e.join(userA, team, userC, false)

	e.expect(e.do(userA, "PATCH", p+userA, map[string]string{"role": "member"}), http.StatusConflict, "last_admin")
	e.expect(e.do(userA, "DELETE", p+userA, nil), http.StatusConflict, "last_admin")
	e.expect(e.do(userA, "PATCH", p+userB, map[string]string{"role": "owner"}), http.StatusBadRequest, "invalid_role")
	e.expect(e.do(userA, "PATCH", p+userC, map[string]string{"role": "admin"}), http.StatusNotFound, "not_found") // pending
	e.expect(e.do(userC, "DELETE", p+userC, nil), http.StatusNoContent, "")                                       // a pending member leaves
	e.expect(e.do(userA, "PATCH", p+userB, map[string]string{"role": "admin"}), http.StatusNoContent, "")
	e.expect(e.do(userA, "PATCH", p+userA, map[string]string{"role": "member"}), http.StatusNoContent, "")
	e.expect(e.do(userB, "DELETE", p+userB, nil), http.StatusConflict, "last_admin")
	e.expect(e.do(userA, "DELETE", p+userA, nil), http.StatusNoContent, "") // a member leaves
	e.expect(e.do(userA, "GET", "/api/v1/teams/"+team, nil), http.StatusNotFound, "not_member")
	if d := decode[Detail](t, e.do(userB, "GET", "/api/v1/teams/"+team, nil)); len(d.Members) != 1 || d.Members[0].Role != "admin" {
		t.Fatalf("left %+v", d.Members)
	}
}

func TestLeavingAndRemovalDropSharesAndKeys(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team
	e.join(userA, team, userB, true)
	e.join(userA, team, userC, true)
	e.expect(e.do(userA, "PUT", p+"/keys", map[string]any{"epoch": 1, "wrapped": map[string]string{userA: b64, userB: b64, userC: b64}}), http.StatusNoContent, "")
	share := "5a5a5a5a-0000-4000-8000-000000000001"
	for _, u := range []string{userA, userB, userC} {
		e.expect(e.do(userA, "PUT", p+"/shares/"+share+"/"+u, map[string]string{"scope": "all", "body": b64}), http.StatusOK, "")
	}
	e.expect(e.do(userB, "DELETE", p+"/members/"+userB, nil), http.StatusNoContent, "") // leaves
	e.expect(e.do(userA, "DELETE", p+"/members/"+userC, nil), http.StatusNoContent, "") // removed
	e.expect(e.do(userB, "DELETE", p+"/members/"+userB, nil), http.StatusNotFound, "not_member")
	if n := e.count(`select count(*) from team_shares where member_id <> $1`, userA); n != 0 {
		t.Fatalf("%d shares of former members", n)
	}
	if n := e.count(`select count(*) from team_keys where user_id <> $1`, userA); n != 0 {
		t.Fatalf("%d keys of former members", n)
	}
}

func TestSharesVisibilityAndCap(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team + "/shares/"
	e.join(userA, team, userB, true)
	e.join(userA, team, userC, false)
	s1 := "5a5a5a5a-0000-4000-8000-000000000001"
	e.expect(e.do(userA, "PUT", p+s1+"/"+userC, map[string]string{"scope": "all", "body": b64}), http.StatusUnprocessableEntity, "not_member")
	e.expect(e.do(userA, "PUT", p+s1+"/"+userB, map[string]string{"scope": "some", "body": b64}), http.StatusBadRequest, "invalid_scope")
	e.expect(e.do(userA, "PUT", p+s1+"/"+userB, map[string]string{"scope": "all", "body": "not base64!"}), http.StatusBadRequest, "invalid_body")
	e.expect(e.do(userA, "PUT", p+s1+"/"+userA, map[string]string{"scope": "all", "body": "YQ=="}), http.StatusOK, "")
	rec := e.do(userA, "PUT", p+s1+"/"+userB, map[string]string{"scope": "all", "body": b64})
	e.expect(rec, http.StatusOK, "")
	rec = e.do(userA, "PUT", p+s1+"/"+userB, map[string]string{"scope": "members", "body": b64})
	if s := decode[Share](t, rec); s.Version != 2 || s.Scope != "members" || s.MemberID != userB {
		t.Fatalf("upsert %+v", s)
	}

	admin := decode[[]Share](t, e.do(userA, "GET", "/api/v1/teams/"+team+"/shares", nil))
	if len(admin) != 2 || admin[0].MemberID != userA || admin[0].Body == nil || *admin[0].Body != "YQ==" || admin[1].Body != nil {
		t.Fatalf("admin sees %+v", admin)
	}
	member := decode[[]Share](t, e.do(userB, "GET", "/api/v1/teams/"+team+"/shares", nil))
	if len(member) != 1 || member[0].MemberID != userB || member[0].Body == nil || *member[0].Body != b64 {
		t.Fatalf("member sees %+v", member)
	}

	e.expect(e.do(userA, "DELETE", p+s1+"/"+userB, nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "DELETE", p+s1+"/"+userB, nil), http.StatusNoContent, "")
	if got := e.do(userB, "GET", "/api/v1/teams/"+team+"/shares", nil); got.Body.String() != "[]\n" && got.Body.String() != "[]" {
		t.Fatalf("after delete: %s", got.Body)
	}
	e.expect(e.do(userA, "DELETE", p+s1, nil), http.StatusNoContent, "")
	if n := e.count(`select count(*) from team_shares`); n != 0 {
		t.Fatalf("%d left", n)
	}

	// 100 distinct shares per team; another member's row of one is not a new share.
	if _, err := e.pool.Exec(ctx, `insert into team_shares (team_id, share_id, member_id, scope, body)
		select $1, gen_random_uuid(), $2, 'all', 'eA==' from generate_series(1, 99)`, team, userA); err != nil {
		t.Fatal(err)
	}
	e.expect(e.do(userA, "PUT", p+s1+"/"+userA, map[string]string{"scope": "all", "body": b64}), http.StatusOK, "")
	e.expect(e.do(userA, "PUT", p+s1+"/"+userB, map[string]string{"scope": "all", "body": b64}), http.StatusOK, "")
	e.expect(e.do(userA, "PUT", p+otherID+"/"+userA, map[string]string{"scope": "all", "body": b64}), http.StatusUnprocessableEntity, "share_limit")
}

func TestRecipientReplaceDropsSharesAndKeys(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team
	e.join(userA, team, userB, true)
	e.expect(e.do(userA, "PUT", p+"/keys", map[string]any{"epoch": 1, "wrapped": map[string]string{userA: b64, userB: b64}}), http.StatusNoContent, "")
	share := "5a5a5a5a-0000-4000-8000-000000000001"
	for _, u := range []string{userA, userB} {
		e.expect(e.do(userA, "PUT", p+"/shares/"+share+"/"+u, map[string]string{"scope": "all", "body": b64}), http.StatusOK, "")
	}

	e.expect(e.do(userB, "PUT", "/api/v1/me/recipient", Recipient{Recipient: "age1short", Fingerprint: "0000 0000 0000 0000"}), http.StatusBadRequest, "invalid_recipient")
	e.expect(e.do(userB, "PUT", "/api/v1/me/recipient", Recipient{Recipient: recipientOf(userB, 1), Fingerprint: "0000"}), http.StatusBadRequest, "invalid_fingerprint")

	e.setRecipient(userB, 0) // the same one again keeps everything
	if n := e.count(`select count(*) from team_shares where member_id = $1`, userB) + e.count(`select count(*) from team_keys where user_id = $1`, userB); n != 2 {
		t.Fatalf("re-publishing the same recipient dropped data (%d left)", n)
	}
	e.setRecipient(userB, 1)
	if n := e.count(`select count(*) from team_shares where member_id = $1`, userB) + e.count(`select count(*) from team_keys where user_id = $1`, userB); n != 0 {
		t.Fatalf("a new recipient kept %d rows sealed to the old one", n)
	}
	if n := e.count(`select count(*) from team_shares where member_id = $1`, userA) + e.count(`select count(*) from team_keys where user_id = $1`, userA); n != 2 {
		t.Fatal("B's new recipient dropped A's rows")
	}
	d := decode[Detail](t, e.do(userA, "GET", p, nil))
	for _, m := range d.Members {
		if m.UserID == userB && (*m.Recipient != recipientOf(userB, 1) || m.HasKey) {
			t.Fatalf("B after replace %+v", m)
		}
	}
}

func TestKeyEpochs(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team
	e.join(userA, team, userB, true)
	e.join(userA, team, userC, false)
	put := func(epoch int, wrapped map[string]string, status int, code string) {
		t.Helper()
		e.expect(e.do(userA, "PUT", p+"/keys", map[string]any{"epoch": epoch, "wrapped": wrapped}), status, code)
	}
	put(1, map[string]string{}, http.StatusBadRequest, "invalid_wrapped")
	put(1, map[string]string{"x": b64}, http.StatusBadRequest, "invalid_wrapped")
	put(1, map[string]string{userA: "!"}, http.StatusBadRequest, "invalid_wrapped")
	put(0, map[string]string{userA: b64}, http.StatusPreconditionFailed, "version_mismatch") // no key yet: 0 is not current+1
	put(2, map[string]string{userA: b64}, http.StatusPreconditionFailed, "version_mismatch")
	put(1, map[string]string{userA: b64, userC: b64}, http.StatusUnprocessableEntity, "not_member") // C is pending
	put(1, map[string]string{userA: b64, userD: b64}, http.StatusUnprocessableEntity, "not_member")
	if n := e.count(`select epoch from teams where team_id = $1`, team); n != 0 {
		t.Fatal("a refused publish changed the epoch")
	}
	e.expect(e.do(userB, "GET", p+"/keys/me", nil), http.StatusNotFound, "no_key")
	put(1, map[string]string{userA: b64}, http.StatusNoContent, "")
	put(1, map[string]string{userB: "Yg=="}, http.StatusNoContent, "") // adds B's wrap at the current epoch
	if k := decode[Key](t, e.do(userB, "GET", p+"/keys/me", nil)); k.Epoch != 1 || k.Wrapped != "Yg==" {
		t.Fatalf("B's key %+v", k)
	}
	e.expect(e.do(userC, "GET", p+"/keys/me", nil), http.StatusNotFound, "not_member")

	e.expect(e.do(userB, "POST", p+"/rows", map[string]string{"kind": "usage", "key": "aa", "body": "u"}), http.StatusCreated, "")
	put(1, map[string]string{userA: b64}, http.StatusNoContent, "") // same epoch keeps rows
	if n := e.count(`select count(*) from team_rows`); n != 1 {
		t.Fatal("a same-epoch publish dropped rows")
	}
	put(3, map[string]string{userA: b64}, http.StatusPreconditionFailed, "version_mismatch")
	put(2, map[string]string{userA: b64}, http.StatusNoContent, "") // rotate, without B
	if n := e.count(`select epoch from teams where team_id = $1`, team); n != 2 {
		t.Fatalf("epoch %d", n)
	}
	if n := e.count(`select count(*) from team_rows`) + e.count(`select count(*) from team_keys where epoch < 2`); n != 0 {
		t.Fatal("rotation kept rows or old keys")
	}
	e.expect(e.do(userB, "GET", p+"/keys/me", nil), http.StatusNotFound, "no_key")
	if d := decode[Detail](t, e.do(userA, "GET", p, nil)); d.Epoch != 2 {
		t.Fatalf("detail epoch %d", d.Epoch)
	}
	put(1, map[string]string{userA: b64}, http.StatusPreconditionFailed, "version_mismatch")
}

func TestTeamRows(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team + "/rows"
	e.join(userA, team, userB, true)

	if l := decode[[]Row](t, e.do(userB, "GET", p, nil)); len(l) != 0 { // no kind: every kind, as /sync/rows
		t.Fatalf("list %+v", l)
	}
	e.expect(e.do(userB, "GET", p+"?kind=settings", nil), http.StatusBadRequest, "invalid_kind")
	e.expect(e.do(userB, "POST", p, map[string]string{"kind": "settings", "body": "x"}), http.StatusBadRequest, "invalid_kind")
	e.expect(e.do(userB, "POST", p, map[string]string{"kind": "usage", "key": "XY", "body": "x"}), http.StatusBadRequest, "invalid_key")
	e.expect(e.do(userB, "POST", p, map[string]string{"kind": "usage", "key": "aa", "body": ""}), http.StatusBadRequest, "invalid_body")

	rec := e.do(userB, "POST", p, map[string]string{"kind": "usage", "key": "aa", "body": "one"})
	e.expect(rec, http.StatusCreated, "")
	if r := decode[Row](t, rec); r.Version != 1 || r.Body != "one" {
		t.Fatalf("created %+v", r)
	}
	e.expect(e.do(userA, "POST", p, map[string]string{"kind": "usage", "key": "aa", "body": "x"}), http.StatusConflict, "exists")
	e.expect(e.do(userA, "PUT", p+"/usage/aa", map[string]string{"body": "two"}), http.StatusPreconditionRequired, "if_match_required")
	e.expect(e.do(userA, "PUT", p+"/usage/aa", map[string]string{"body": "two"}, "If-Match", "x"), http.StatusBadRequest, "invalid_if_match")
	e.expect(e.do(userA, "PUT", p+"/usage/aa", map[string]string{"body": "two"}, "If-Match", "2"), http.StatusPreconditionFailed, "version_mismatch")
	e.expect(e.do(userA, "PUT", p+"/usage/bb", map[string]string{"body": "two"}, "If-Match", "1"), http.StatusNotFound, "not_found")
	rec = e.do(userA, "PUT", p+"/usage/aa", map[string]string{"body": "two"}, "If-Match", "1")
	e.expect(rec, http.StatusOK, "")
	if r := decode[Row](t, rec); r.Version != 2 || r.Body != "two" {
		t.Fatalf("updated %+v", r)
	}
	e.expect(e.do(userB, "PUT", p+"/usage/aa", map[string]string{"body": "three"}, "If-Match", "1"), http.StatusPreconditionFailed, "version_mismatch")
	if l := decode[[]Row](t, e.do(userB, "GET", p+"?kind=usage", nil)); len(l) != 1 || l[0].Version != 2 {
		t.Fatalf("list %+v", l)
	}
	e.expect(e.do(userB, "DELETE", p+"/usage/aa", nil), http.StatusNoContent, "")
	e.expect(e.do(userB, "DELETE", p+"/usage/aa", nil), http.StatusNoContent, "")

	// Another team's rows are not this team's.
	other := e.createTeam(userD, "Other")
	e.expect(e.do(userD, "POST", "/api/v1/teams/"+other+"/rows", map[string]string{"kind": "usage", "key": "aa", "body": "d"}), http.StatusCreated, "")
	if l := decode[[]Row](t, e.do(userB, "GET", p+"?kind=usage", nil)); len(l) != 0 {
		t.Fatalf("B sees %+v", l)
	}

	// 500 rows per team.
	if _, err := e.pool.Exec(ctx, `insert into team_rows (team_id, kind, key, body)
		select $1, 'usage', lpad(to_hex(i), 4, '0'), 'x' from generate_series(1, 500) i`, team); err != nil {
		t.Fatal(err)
	}
	e.expect(e.do(userB, "POST", p, map[string]string{"kind": "usage", "key": "ffffff", "body": "x"}), http.StatusUnprocessableEntity, "row_limit")
}

func TestUserDeletionCascades(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	solo := e.createTeam(userD, "Solo")
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team
	e.join(userA, team, userB, true)
	e.join(userA, team, userC, false)
	e.expect(e.do(userA, "PUT", p+"/keys", map[string]any{"epoch": 1, "wrapped": map[string]string{userA: b64, userB: b64}}), http.StatusNoContent, "")
	for _, u := range []string{userA, userB} {
		e.expect(e.do(userA, "PUT", p+"/shares/5a5a5a5a-0000-4000-8000-000000000001/"+u, map[string]string{"scope": "all", "body": b64}), http.StatusOK, "")
	}
	e.codeInvite(userA, team, map[string]any{})

	// The sole admin expires: the longest-standing active member (B) becomes admin.
	if _, err := e.pool.Exec(ctx, `delete from users where user_id = $1`, userA); err != nil {
		t.Fatal(err)
	}
	if n := e.count(`select count(*) from team_members where user_id = $1`, userA) +
		e.count(`select count(*) from team_shares where member_id = $1`, userA) +
		e.count(`select count(*) from team_keys where user_id = $1`, userA) +
		e.count(`select count(*) from user_recipients where user_id = $1`, userA); n != 0 {
		t.Fatalf("%d rows of a deleted user", n)
	}
	if d := decode[Detail](t, e.do(userB, "GET", p, nil)); d.Role != "admin" || len(d.Members) != 2 {
		t.Fatalf("after A's deletion %+v", d)
	}
	// e.join made one invite each for B and C, and codeInvite a third: all outlive their creator.
	if n := e.count(`select count(*) from team_invites where team_id = $1 and created_by is null`, team); n != 3 {
		t.Fatalf("%d invites outlived their creator, want 3", n)
	}

	// A team left with no active member goes.
	if _, err := e.pool.Exec(ctx, `delete from users where user_id = $1`, userB); err != nil {
		t.Fatal(err)
	}
	if _, err := e.pool.Exec(ctx, `delete from users where user_id = $1`, userD); err != nil {
		t.Fatal(err)
	}
	for _, id := range []string{team, solo} {
		if n := e.count(`select count(*) from teams where team_id = $1`, id); n != 0 {
			t.Fatalf("team %s outlived its last active member", id)
		}
	}
	if n := e.count(`select (select count(*) from team_members) + (select count(*) from team_invites)
		+ (select count(*) from team_shares) + (select count(*) from team_keys) + (select count(*) from team_rows)`); n != 0 {
		t.Fatalf("%d team rows outlived the teams", n)
	}
}

func TestReadHeld(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	team := e.createTeam(userA, "Team")
	e.join(userA, team, userB, true)
	e.expect(e.do(userA, "PUT", "/api/v1/teams/"+team+"/keys", map[string]any{"epoch": 1, "wrapped": map[string]string{userA: b64, userB: "Yg=="}}), http.StatusNoContent, "")
	e.expect(e.do(userA, "PUT", "/api/v1/teams/"+team+"/shares/5a5a5a5a-0000-4000-8000-000000000001/"+userB, map[string]string{"scope": "all", "body": "Yg=="}), http.StatusOK, "")
	held, err := ReadHeld(ctx, e.pool, userB)
	if err != nil {
		t.Fatal(err)
	}
	if held.Recipient == nil || held.Recipient.Recipient != recipientOf(userB, 0) || len(held.Teams) != 1 ||
		held.Teams[0].Role != "member" || len(held.TeamShares) != 1 || held.TeamShares[0].Body != "Yg==" ||
		len(held.TeamKeys) != 1 || held.TeamKeys[0].Wrapped != "Yg==" {
		t.Fatalf("held %+v", held)
	}
	if _, err := e.pool.Exec(ctx, `delete from user_recipients where user_id = $1`, userD); err != nil {
		t.Fatal(err)
	}
	held, err = ReadHeld(ctx, e.pool, userD)
	if err != nil || held.Recipient != nil || held.Teams == nil || len(held.Teams) != 0 || held.TeamShares == nil || held.TeamKeys == nil {
		t.Fatalf("empty held %+v %v", held, err)
	}
}

func TestDatabaseGone(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	e.pool.Close()
	for _, c := range []struct {
		method, path string
		body         any
	}{
		{"GET", "/api/v1/teams/" + team, nil},
		{"GET", "/api/v1/teams/" + team + "/shares", nil},
	} {
		if rec := e.do(userA, c.method, c.path, c.body); rec.Code < 500 {
			t.Errorf("%s %s: %d", c.method, c.path, rec.Code)
		}
	}
}
