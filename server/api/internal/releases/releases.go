// Package releases answers GET /api/v1/releases/latest, the latest published HaryX release, so
// the CLI (and the apps, through it), the landing page and the install scripts ask HaryX instead
// of GitHub. The API looks the release up on GitHub and keeps it for TTL, so no client meets
// GitHub's per-address rate limit. The files themselves still download from GitHub.
//
// The answer keeps GitHub's key names, trimmed to what clients read:
// {tag_name, published_at, body, html_url, assets: [{name, browser_download_url, size}]}.
// GitHub never names a draft or a pre-release as latest, so neither does this.
package releases

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"sync"
	"time"

	"github.com/conghai20/haryx/server/api/internal/web"
)

const (
	// GitHubLatest is where the release is looked up.
	GitHubLatest = "https://api.github.com/repos/conghai20/haryx/releases/latest"
	// TTL: a published release reaches clients within this long.
	TTL = 10 * time.Minute
	// failureBackoff: after a failed lookup with nothing cached, requests fail fast for this long
	// rather than each waiting on GitHub again.
	failureBackoff = time.Minute
	fetchTimeout   = 10 * time.Second
	maxBody        = 1 << 20
)

// Asset is one file attached to a release.
type Asset struct {
	Name string `json:"name"`
	URL  string `json:"browser_download_url"`
	Size int64  `json:"size"`
}

// Release is the part of a GitHub release object clients read.
type Release struct {
	Tag         string  `json:"tag_name"`
	PublishedAt string  `json:"published_at"`
	Body        string  `json:"body"`
	HTMLURL     string  `json:"html_url"`
	Assets      []Asset `json:"assets"`
}

// Latest serves the latest release from a cache it refills from source. Safe for concurrent use;
// one lookup runs at a time.
type Latest struct {
	source string
	client *http.Client
	now    func() time.Time

	mu          sync.Mutex
	release     *Release
	fetched     time.Time
	failedUntil time.Time
}

// New looks releases up at source (GitHubLatest in production).
func New(source string) *Latest {
	return &Latest{source: source, client: &http.Client{Timeout: fetchTimeout}, now: time.Now}
}

func (l *Latest) ServeHTTP(w http.ResponseWriter, _ *http.Request) {
	release, err := l.get()
	if err != nil {
		slog.Error("latest release", "err", err)
		web.Error(w, http.StatusBadGateway, "release_unavailable")
		return
	}
	web.JSON(w, http.StatusOK, release)
}

// get returns the cached release while it is fresh, else looks it up. A failed lookup keeps
// serving the last good release (for another TTL) rather than failing.
func (l *Latest) get() (*Release, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	now := l.now()
	if l.release != nil && now.Sub(l.fetched) < TTL {
		return l.release, nil
	}
	if l.release == nil && now.Before(l.failedUntil) {
		return nil, errors.New("the last lookup failed less than a minute ago")
	}
	release, err := l.fetch()
	if err != nil {
		if l.release != nil {
			slog.Warn("latest release lookup failed; serving the cached one", "err", err)
			l.fetched = now
			return l.release, nil
		}
		l.failedUntil = now.Add(failureBackoff)
		return nil, err
	}
	l.release, l.fetched = release, now
	return release, nil
}

func (l *Latest) fetch() (*Release, error) {
	req, err := http.NewRequest(http.MethodGet, l.source, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("Accept", "application/vnd.github+json")
	req.Header.Set("User-Agent", "haryx-api")
	resp, err := l.client.Do(req)
	if err != nil {
		return nil, fmt.Errorf("could not reach %s: %w", l.source, err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("%s answered %s", l.source, resp.Status)
	}
	var release Release
	if err := json.NewDecoder(io.LimitReader(resp.Body, maxBody)).Decode(&release); err != nil {
		return nil, fmt.Errorf("unexpected answer from %s: %w", l.source, err)
	}
	if release.Tag == "" {
		return nil, fmt.Errorf("%s named no release", l.source)
	}
	if release.Assets == nil {
		release.Assets = []Asset{}
	}
	return &release, nil
}
