package objstore

import (
	"bytes"
	"context"
	"fmt"
	"io"
	"sort"
	"sync"
	"time"
)

// Memory is an in-memory Store for tests. URLs are `mem://` and can be fed back to UploadPart
// and Download, as a client would use the real ones.
type Memory struct {
	mu      sync.Mutex
	objects map[string][]byte
	uploads map[string]*memUpload
	next    int
}

type memUpload struct {
	key   string
	parts map[int][]byte
}

func NewMemory() *Memory {
	return &Memory{objects: map[string][]byte{}, uploads: map[string]*memUpload{}}
}

func (m *Memory) CreateUpload(_ context.Context, key string) (string, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.next++
	id := fmt.Sprintf("u%d", m.next)
	m.uploads[id] = &memUpload{key: key, parts: map[int][]byte{}}
	return id, nil
}

func (m *Memory) PartURL(key, uploadID string, number int, size int64) (string, time.Time) {
	return fmt.Sprintf("mem://%s?uploadId=%s&part=%d&size=%d", key, uploadID, number, size), time.Now().Add(time.Hour)
}

// UploadPart stores a part as a client's PUT to the part URL would, returning its ETag.
func (m *Memory) UploadPart(key, uploadID string, number int, body []byte) (string, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	u := m.uploads[uploadID]
	if u == nil || u.key != key {
		return "", ErrNotFound
	}
	u.parts[number] = append([]byte(nil), body...)
	return fmt.Sprintf("\"etag-%d\"", number), nil
}

func (m *Memory) CompleteUpload(_ context.Context, key, uploadID string, parts []Part) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	u := m.uploads[uploadID]
	if u == nil || u.key != key {
		return ErrNotFound
	}
	sort.Slice(parts, func(i, j int) bool { return parts[i].Number < parts[j].Number })
	var all []byte
	for _, p := range parts {
		b, ok := u.parts[p.Number]
		if !ok || p.ETag != fmt.Sprintf("\"etag-%d\"", p.Number) {
			return fmt.Errorf("memory: bad part %d", p.Number)
		}
		all = append(all, b...)
	}
	m.objects[key] = all
	delete(m.uploads, uploadID)
	return nil
}

func (m *Memory) AbortUpload(_ context.Context, _ string, uploadID string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	delete(m.uploads, uploadID)
	return nil
}

func (m *Memory) Size(_ context.Context, key string) (int64, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	b, ok := m.objects[key]
	if !ok {
		return 0, ErrNotFound
	}
	return int64(len(b)), nil
}

func (m *Memory) GetURL(key string) (string, time.Time) {
	return "mem://" + key, time.Now().Add(time.Hour)
}

func (m *Memory) Put(_ context.Context, key string, body []byte) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.objects[key] = append([]byte(nil), body...)
	return nil
}

func (m *Memory) Get(_ context.Context, key string) (io.ReadCloser, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	b, ok := m.objects[key]
	if !ok {
		return nil, ErrNotFound
	}
	return io.NopCloser(bytes.NewReader(b)), nil
}

func (m *Memory) Delete(_ context.Context, key string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	delete(m.objects, key)
	return nil
}

// Keys lists the stored objects (tests).
func (m *Memory) Keys() []string {
	m.mu.Lock()
	defer m.mu.Unlock()
	var out []string
	for k := range m.objects {
		out = append(out, k)
	}
	sort.Strings(out)
	return out
}
