package teams

import (
	"net/http"
	"testing"
)

func TestShareLabels(t *testing.T) {
	e := newEnv(t)
	team := e.createTeam(userA, "Team")
	p := "/api/v1/teams/" + team
	e.join(userA, team, userB, true)
	e.join(userA, team, userC, true)
	s1 := "5a5a5a5a-0000-4000-8000-000000000001" // A and B
	s2 := "5a5a5a5a-0000-4000-8000-000000000002" // A only
	s3 := "5a5a5a5a-0000-4000-8000-000000000003" // C only
	label := func(share string, epoch int, status int, code string) {
		t.Helper()
		e.expect(e.do(userA, "PUT", p+"/share-labels/"+share, map[string]any{"label": b64, "epoch": epoch}), status, code)
	}
	labelsOf := func(user string) []Label {
		t.Helper()
		rec := e.do(user, "GET", p+"/share-labels", nil)
		e.expect(rec, http.StatusOK, "")
		return decode[[]Label](t, rec)
	}

	// No team key yet: no epoch to seal to.
	label(s1, 0, http.StatusPreconditionFailed, "version_mismatch")
	e.expect(e.do(userA, "PUT", p+"/keys", map[string]any{"epoch": 1, "wrapped": map[string]string{userA: b64, userB: b64, userC: b64}}), http.StatusNoContent, "")
	for _, row := range [][2]string{{s1, userA}, {s1, userB}, {s2, userA}, {s3, userC}} {
		e.expect(e.do(userA, "PUT", p+"/shares/"+row[0]+"/"+row[1], map[string]string{"scope": "members", "body": b64}), http.StatusOK, "")
	}

	e.expect(e.do(userA, "PUT", p+"/share-labels/"+s1, map[string]any{"label": "not base64!", "epoch": 1}), http.StatusBadRequest, "invalid_label")
	label(s1, 0, http.StatusPreconditionFailed, "version_mismatch")
	label(s1, 2, http.StatusPreconditionFailed, "version_mismatch")
	label(otherID, 1, http.StatusNotFound, "not_found") // a share with no row
	label(s1, 1, http.StatusOK, "")
	label(s2, 1, http.StatusOK, "")
	label(s3, 1, http.StatusOK, "")
	rec := e.do(userA, "PUT", p+"/share-labels/"+s1, map[string]any{"label": "Yg==", "epoch": 1})
	if l := decode[Label](t, rec); l.ShareID != s1 || l.Label != "Yg==" || l.Epoch != 1 || l.Version != 2 {
		t.Fatalf("upsert %+v", l)
	}

	// Admins see every label; a member only those of the shares they hold.
	if got := labelsOf(userA); len(got) != 3 || got[0].ShareID != s1 || got[0].Version != 2 {
		t.Fatalf("admin sees %+v", got)
	}
	if got := labelsOf(userB); len(got) != 1 || got[0].ShareID != s1 {
		t.Fatalf("B sees %+v", got)
	}
	e.expect(e.do(userD, "GET", p+"/share-labels", nil), http.StatusNotFound, "not_member")

	// B's row goes: so does B's view of the label, which A's row keeps.
	e.expect(e.do(userA, "DELETE", p+"/shares/"+s1+"/"+userB, nil), http.StatusNoContent, "")
	if got := labelsOf(userB); len(got) != 0 {
		t.Fatalf("B sees %+v after losing the share", got)
	}
	// Removing the only holder of s3 drops its label; deleting s2 drops its label.
	e.expect(e.do(userA, "DELETE", p+"/members/"+userC, nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "DELETE", p+"/shares/"+s2, nil), http.StatusNoContent, "")
	if n := e.count(`select count(*) from team_share_labels where share_id <> $1`, s1); n != 0 {
		t.Fatalf("%d labels outlived their shares", n)
	}

	// A new epoch wipes the labels: they were sealed to the old key.
	e.expect(e.do(userA, "PUT", p+"/keys", map[string]any{"epoch": 2, "wrapped": map[string]string{userA: b64}}), http.StatusNoContent, "")
	if got := labelsOf(userA); len(got) != 0 {
		t.Fatalf("labels kept across a new epoch: %+v", got)
	}
	label(s1, 1, http.StatusPreconditionFailed, "version_mismatch")
	label(s1, 2, http.StatusOK, "")

	// The team goes: so do its labels.
	e.expect(e.do(userA, "DELETE", p, nil), http.StatusNoContent, "")
	if n := e.count(`select count(*) from team_share_labels`); n != 0 {
		t.Fatalf("%d labels outlived the team", n)
	}
}
