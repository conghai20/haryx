package objstore

import (
	"bytes"
	"context"
	"io"
	"net/http"
	"os"
	"strings"
	"testing"
)

// TestLive runs against a real S3 store when HARYX_S3_TEST_ENDPOINT is set (deploy/seaweedfs
// test: see server/api/test-s3.sh). Both endpoints are the same there, so URLs are usable as-is.
func TestLive(t *testing.T) {
	ep := os.Getenv("HARYX_S3_TEST_ENDPOINT")
	if ep == "" {
		t.Skip("HARYX_S3_TEST_ENDPOINT not set")
	}
	// The public address clients use, when it differs (a proxy in front of the store).
	public := os.Getenv("HARYX_S3_TEST_PUBLIC")
	if public == "" {
		public = ep
	}
	ak, sk := os.Getenv("HARYX_S3_TEST_ACCESS_KEY"), os.Getenv("HARYX_S3_TEST_SECRET_KEY")
	if ak == "" {
		ak, sk = "test", "testsecret"
	}
	bucket := os.Getenv("HARYX_S3_TEST_BUCKET")
	if bucket == "" {
		bucket = "haryx-test"
	}
	s, err := New(Config{Internal: ep, Public: public, Bucket: bucket, AccessKey: ak, SecretKey: sk})
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	if err := s.EnsureBucket(ctx); err != nil {
		t.Fatal(err)
	}
	if err := s.EnsureBucket(ctx); err != nil {
		t.Fatal("second EnsureBucket:", err)
	}
	key := "live-test/abcd"
	id, err := s.CreateUpload(ctx, key)
	if err != nil {
		t.Fatal(err)
	}
	part1 := bytes.Repeat([]byte("a"), 5<<20)
	part2 := []byte("tail")
	var parts []Part
	for i, body := range [][]byte{part1, part2} {
		u, _ := s.PartURL(key, id, i+1, int64(len(body)))
		req, _ := http.NewRequest(http.MethodPut, u, bytes.NewReader(body))
		res, err := http.DefaultClient.Do(req)
		if err != nil || res.StatusCode != 200 {
			b, _ := io.ReadAll(res.Body)
			t.Fatalf("part %d: %v %d %s", i+1, err, res.StatusCode, b)
		}
		parts = append(parts, Part{i + 1, res.Header.Get("ETag")})
		res.Body.Close()
	}
	// A part URL is signed for its length: a longer body is refused.
	u, _ := s.PartURL(key, id, 3, 4)
	req, _ := http.NewRequest(http.MethodPut, u, strings.NewReader("too long"))
	if res, err := http.DefaultClient.Do(req); err == nil && res.StatusCode == 200 {
		t.Fatal("a part longer than its signed length was accepted")
	}
	if err := s.CompleteUpload(ctx, key, id, parts); err != nil {
		t.Fatal(err)
	}
	if n, err := s.Size(ctx, key); err != nil || n != int64(len(part1)+len(part2)) {
		t.Fatalf("size %d %v", n, err)
	}
	g, _ := s.GetURL(key)
	res, err := http.Get(g)
	if err != nil || res.StatusCode != 200 {
		t.Fatalf("get url: %v %d", err, res.StatusCode)
	}
	got, _ := io.ReadAll(res.Body)
	if !bytes.Equal(got, append(append([]byte(nil), part1...), part2...)) {
		t.Fatal("download differs")
	}
	if err := s.Put(ctx, "live-test/small", []byte("hi")); err != nil {
		t.Fatal(err)
	}
	rc, err := s.Get(ctx, "live-test/small")
	if err != nil {
		t.Fatal(err)
	}
	b, _ := io.ReadAll(rc)
	rc.Close()
	if string(b) != "hi" {
		t.Fatalf("get %q", b)
	}
	for _, k := range []string{key, "live-test/small"} {
		if err := s.Delete(ctx, k); err != nil {
			t.Fatal(err)
		}
		if _, err := s.Size(ctx, k); err != ErrNotFound {
			t.Fatalf("after delete: %v", err)
		}
	}
	id2, _ := s.CreateUpload(ctx, key)
	if err := s.AbortUpload(ctx, key, id2); err != nil {
		t.Fatal(err)
	}
}
