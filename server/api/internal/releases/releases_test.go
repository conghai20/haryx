package releases

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

const githubRelease = `{
	"tag_name": "v0.3.1", "published_at": "2026-12-01T07:00:00Z", "body": "### Fixed\n- x",
	"html_url": "https://github.com/conghai20/haryx/releases/tag/v0.3.1", "draft": false,
	"author": {"login": "someone"},
	"assets": [{"name": "HaryX-0.3.1.dmg", "browser_download_url": "https://x/HaryX-0.3.1.dmg", "size": 100, "uploader": {}}]
}`

// stub serves GitHub's answer; status and body can change between requests.
type stub struct {
	hits   atomic.Int32
	status atomic.Int32
	body   atomic.Value
}

func newStub(t *testing.T) (*stub, *Latest, *time.Time) {
	s := &stub{}
	s.status.Store(http.StatusOK)
	s.body.Store(githubRelease)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		s.hits.Add(1)
		if r.Header.Get("User-Agent") == "" {
			t.Error("GitHub needs a User-Agent")
		}
		w.WriteHeader(int(s.status.Load()))
		_, _ = w.Write([]byte(s.body.Load().(string)))
	}))
	t.Cleanup(srv.Close)
	now := time.Date(2026, 12, 1, 0, 0, 0, 0, time.UTC)
	l := New(srv.URL)
	l.now = func() time.Time { return now }
	return s, l, &now
}

func serve(l *Latest) (int, map[string]any) {
	rec := httptest.NewRecorder()
	l.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/api/v1/releases/latest", nil))
	var body map[string]any
	_ = json.Unmarshal(rec.Body.Bytes(), &body)
	return rec.Code, body
}

func TestAnswersTheTrimmedRelease(t *testing.T) {
	_, l, _ := newStub(t)
	code, body := serve(l)
	if code != http.StatusOK || body["tag_name"] != "v0.3.1" || body["body"] != "### Fixed\n- x" {
		t.Fatalf("%d %v", code, body)
	}
	if _, ok := body["author"]; ok {
		t.Error("author not trimmed")
	}
	asset := body["assets"].([]any)[0].(map[string]any)
	if asset["browser_download_url"] != "https://x/HaryX-0.3.1.dmg" || asset["size"] != 100.0 || asset["uploader"] != nil {
		t.Errorf("asset %v", asset)
	}
}

func TestCachesForTTL(t *testing.T) {
	s, l, now := newStub(t)
	serve(l)
	serve(l)
	if s.hits.Load() != 1 {
		t.Fatalf("hits %d, want 1", s.hits.Load())
	}
	*now = now.Add(TTL)
	s.body.Store(strings.Replace(githubRelease, "v0.3.1", "v0.3.2", 1))
	if _, body := serve(l); body["tag_name"] != "v0.3.2" || s.hits.Load() != 2 {
		t.Fatalf("after TTL: %v, hits %d", body["tag_name"], s.hits.Load())
	}
}

func TestFailedLookupKeepsTheCachedRelease(t *testing.T) {
	s, l, now := newStub(t)
	serve(l)
	*now = now.Add(TTL)
	s.status.Store(http.StatusInternalServerError)
	if code, body := serve(l); code != http.StatusOK || body["tag_name"] != "v0.3.1" {
		t.Fatalf("%d %v", code, body)
	}
	// The failure counts as a lookup: no retry until another TTL has passed.
	serve(l)
	if s.hits.Load() != 2 {
		t.Errorf("hits %d, want 2", s.hits.Load())
	}
}

func TestFailsWithNothingCachedThenBacksOff(t *testing.T) {
	for name, tc := range map[string]struct {
		status int
		body   string
	}{
		"error status": {http.StatusForbidden, `{"message": "API rate limit exceeded"}`},
		"not json":     {http.StatusOK, "not json"},
		"no release":   {http.StatusOK, `{"message": "Not Found"}`},
	} {
		t.Run(name, func(t *testing.T) {
			s, l, now := newStub(t)
			s.status.Store(int32(tc.status))
			s.body.Store(tc.body)
			if code, body := serve(l); code != http.StatusBadGateway || body["error"] != "release_unavailable" {
				t.Fatalf("%d %v", code, body)
			}
			serve(l)
			if s.hits.Load() != 1 {
				t.Errorf("hits %d within the backoff, want 1", s.hits.Load())
			}
			*now = now.Add(failureBackoff)
			s.status.Store(http.StatusOK)
			s.body.Store(githubRelease)
			if code, _ := serve(l); code != http.StatusOK {
				t.Errorf("after the backoff: %d", code)
			}
		})
	}
}

func TestUnreachableSource(t *testing.T) {
	l := New("http://127.0.0.1:1/releases/latest")
	if code, _ := serve(l); code != http.StatusBadGateway {
		t.Fatalf("%d, want 502", code)
	}
}
