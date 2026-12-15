package sync

import (
	"bytes"
	"context"
	"fmt"
	"net/http"
	"strings"
	gosync "sync"
	"testing"
)

func TestProfileLifecycle(t *testing.T) {
	e := newEnv(t)
	name := strings.Repeat("ab", 32)
	path := "/api/v1/profiles/" + name

	rec := e.do(userA, "PUT", path, []byte("cipher-1"))
	e.expect(rec, http.StatusOK, "")
	if got := decode[Profile](t, rec); got.Name != name || got.Bytes != 8 || got.UpdatedAt.IsZero() {
		t.Fatalf("put %+v", got)
	}
	rec = e.do(userA, "GET", path, nil)
	if rec.Code != http.StatusOK || rec.Body.String() != "cipher-1" || rec.Header().Get("Content-Type") != "application/octet-stream" {
		t.Fatalf("get: %d %q %q", rec.Code, rec.Body, rec.Header().Get("Content-Type"))
	}
	e.expect(e.do(userA, "PUT", path, []byte("cipher-two")), http.StatusOK, "")
	if rec := e.do(userA, "GET", path, nil); rec.Body.String() != "cipher-two" {
		t.Fatalf("replaced file reads %q", rec.Body)
	}
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/cd", []byte{}), http.StatusOK, "")

	rec = e.do(userA, "GET", "/api/v1/profiles", nil)
	list := decode[[]Profile](t, rec)
	if len(list) != 2 || list[0].Name != name || list[0].Bytes != 10 || list[1].Name != "cd" || list[1].Bytes != 0 {
		t.Fatalf("list %+v", list)
	}

	e.expect(e.do(userA, "DELETE", path, nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "DELETE", path, nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "GET", path, nil), http.StatusNotFound, "not_found")

	for _, bad := range []string{"AB", "profile.json", strings.Repeat("a", 65)} {
		e.expect(e.do(userA, "PUT", "/api/v1/profiles/"+bad, "x"), http.StatusBadRequest, "invalid_name")
		e.expect(e.do(userA, "GET", "/api/v1/profiles/"+bad, nil), http.StatusBadRequest, "invalid_name")
		e.expect(e.do(userA, "DELETE", "/api/v1/profiles/"+bad, nil), http.StatusBadRequest, "invalid_name")
	}
	// Subfolders do not exist.
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/ab/cd", "x"), http.StatusNotFound, "not_found")
}

func TestProfileLegacySize(t *testing.T) {
	e := newEnv(t)
	full := bytes.Repeat([]byte{7}, 10<<20)
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/aa", full), http.StatusOK, "")
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/bb", append(full, 7)), http.StatusRequestEntityTooLarge, "file_too_large")
	if rec := e.do(userA, "GET", "/api/v1/profiles/aa", nil); rec.Body.Len() != 10<<20 {
		t.Fatalf("10 MB file reads back as %d bytes", rec.Body.Len())
	}
	if e.count("profile_files", userA) != 1 {
		t.Fatal("the refused file was stored")
	}
}

// TestProfileMultipart uploads in parts as a client does: start, one URL per part, the parts to
// the store, complete; then downloads through the presigned URL.
func TestProfileMultipart(t *testing.T) {
	e := newEnv(t)
	base := "/api/v1/profiles/" + strings.Repeat("c", 64)
	rec := e.do(userA, "POST", base+"/uploads", nil)
	e.expect(rec, http.StatusOK, "")
	start := decode[struct {
		UploadID string `json:"uploadId"`
		PartSize int64  `json:"partSize"`
		MaxParts int    `json:"maxParts"`
		MaxBytes int64  `json:"maxBytes"`
	}](t, rec)
	if start.UploadID == "" || start.PartSize != partSize || start.MaxBytes != 1<<30 || start.MaxParts < 16 {
		t.Fatalf("start %+v", start)
	}
	key := "users/" + userA + "/" + strings.Repeat("c", 64)
	var parts []map[string]any
	for i, body := range []string{"hello ", "world"} {
		rec := e.do(userA, "POST", fmt.Sprintf("%s/uploads/%s/parts/%d", base, start.UploadID, i+1), map[string]int{"size": len(body)})
		e.expect(rec, http.StatusOK, "")
		if u := decode[map[string]string](t, rec)["url"]; !strings.Contains(u, "part="+fmt.Sprint(i+1)) {
			t.Fatalf("part url %q", u)
		}
		etag, err := e.store.UploadPart(key, start.UploadID, i+1, []byte(body))
		if err != nil {
			t.Fatal(err)
		}
		parts = append(parts, map[string]any{"number": i + 1, "etag": etag})
	}
	for _, bad := range []string{"0", "999"} {
		e.expect(e.do(userA, "POST", base+"/uploads/"+start.UploadID+"/parts/"+bad, map[string]int{"size": 1}), http.StatusBadRequest, "invalid_part")
	}
	e.expect(e.do(userA, "POST", base+"/uploads/"+start.UploadID+"/parts/3", map[string]int64{"size": partSize + 1}), http.StatusBadRequest, "invalid_size")
	e.expect(e.do(userA, "POST", base+"/uploads/"+start.UploadID+"/complete", map[string]any{"parts": []map[string]any{{"number": 2, "etag": "x"}}}), http.StatusBadRequest, "invalid_parts")
	rec = e.do(userA, "POST", base+"/uploads/"+start.UploadID+"/complete", map[string]any{"parts": parts})
	e.expect(rec, http.StatusOK, "")
	if got := decode[Profile](t, rec); got.Bytes != 11 {
		t.Fatalf("complete %+v", got)
	}
	rec = e.do(userA, "GET", base+"/url", nil)
	e.expect(rec, http.StatusOK, "")
	if got := decode[map[string]any](t, rec); got["url"] != "mem://"+key || got["bytes"].(float64) != 11 {
		t.Fatalf("url %+v", got)
	}
	// The old single-request GET still reads it.
	if rec := e.do(userA, "GET", base, nil); rec.Body.String() != "hello world" {
		t.Fatalf("legacy get %q", rec.Body)
	}
	// Another user cannot reach it.
	e.expect(e.do(userB, "GET", base+"/url", nil), http.StatusNotFound, "not_found")
	e.expect(e.do(userB, "POST", base+"/uploads/"+start.UploadID+"/complete", map[string]any{"parts": parts}), http.StatusNotFound, "not_found")
	// An unknown upload, and an abort.
	e.expect(e.do(userA, "POST", base+"/uploads/nope/complete", map[string]any{"parts": parts}), http.StatusNotFound, "not_found")
	e.expect(e.do(userA, "DELETE", base+"/uploads/"+start.UploadID, nil), http.StatusNoContent, "")
}

// TestProfileSweep: a deleted profile's object leaves the store; one written again does not.
func TestProfileSweep(t *testing.T) {
	e := newEnv(t)
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/aa", "one"), http.StatusOK, "")
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/bb", "two"), http.StatusOK, "")
	e.expect(e.do(userA, "DELETE", "/api/v1/profiles/aa", nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "DELETE", "/api/v1/profiles/bb", nil), http.StatusNoContent, "")
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/bb", "again"), http.StatusOK, "")
	for sweepOne(context.Background(), e.pool, e.store) {
	}
	if keys := e.store.Keys(); len(keys) != 1 || !strings.HasSuffix(keys[0], "/bb") {
		t.Fatalf("store holds %v", keys)
	}
	if e.count("profile_trash", userA) != 0 {
		t.Fatal("trash not emptied")
	}
}

func TestProfileIsolation(t *testing.T) {
	e := newEnv(t)
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/ab", "mine"), http.StatusOK, "")

	if rec := e.do(userB, "GET", "/api/v1/profiles", nil); rec.Body.String() != "[]\n" {
		t.Fatalf("B lists %s", rec.Body)
	}
	e.expect(e.do(userB, "GET", "/api/v1/profiles/ab", nil), http.StatusNotFound, "not_found")
	e.expect(e.do(userB, "DELETE", "/api/v1/profiles/ab", nil), http.StatusNoContent, "")
	// B's file with the same name is B's own.
	e.expect(e.do(userB, "PUT", "/api/v1/profiles/ab", "theirs"), http.StatusOK, "")

	if rec := e.do(userA, "GET", "/api/v1/profiles/ab", nil); rec.Body.String() != "mine" {
		t.Fatalf("A's file reads %q after B's attempts", rec.Body)
	}
}

// 10 files per user, held under concurrent uploads; replacing one at the cap still works.
func TestProfileLimit(t *testing.T) {
	e := newEnv(t)
	const n = 15
	codes := make(chan int, n)
	var wg gosync.WaitGroup
	for i := range n {
		wg.Go(func() {
			codes <- e.do(userA, "PUT", fmt.Sprintf("/api/v1/profiles/%02x", i), "x").Code
		})
	}
	wg.Wait()
	close(codes)
	stored := 0
	for c := range codes {
		switch c {
		case http.StatusOK:
			stored++
		case http.StatusUnprocessableEntity:
		default:
			t.Fatalf("status %d", c)
		}
	}
	if stored != 10 || e.count("profile_files", userA) != 10 {
		t.Fatalf("%d stored, %d files; want 10", stored, e.count("profile_files", userA))
	}
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/ffff", "x"), http.StatusUnprocessableEntity, "profile_limit")
	list := decode[[]Profile](t, e.do(userA, "GET", "/api/v1/profiles", nil))
	e.expect(e.do(userA, "PUT", "/api/v1/profiles/"+list[0].Name, "replaced"), http.StatusOK, "")
	e.expect(e.do(userB, "PUT", "/api/v1/profiles/ffff", "x"), http.StatusOK, "")
}
