// Package objstore keeps profile files in an S3-compatible store (SeaweedFS's S3 gateway).
//
// Large files never pass through the API: it hands out presigned URLs (AWS Signature V4, query
// string form) and clients upload in parts and download straight from the store. The API itself
// only starts, completes and aborts uploads, reads sizes and deletes, over the store's internal
// address. Each part URL signs its exact Content-Length, so a client cannot send more than it
// asked for; the finished object's size is checked again on completion.
package objstore

import (
	"bytes"
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"encoding/xml"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"sort"
	"strconv"
	"strings"
	"time"
)

// ErrNotFound: no such object or upload.
var ErrNotFound = errors.New("objstore: not found")

// Part is one uploaded part of a multipart upload.
type Part struct {
	Number int    `json:"number"`
	ETag   string `json:"etag"`
}

// Store is what the profile handlers need; S3 implements it, and tests use a fake.
type Store interface {
	CreateUpload(ctx context.Context, key string) (string, error)
	PartURL(key, uploadID string, number int, size int64) (string, time.Time)
	CompleteUpload(ctx context.Context, key, uploadID string, parts []Part) error
	AbortUpload(ctx context.Context, key, uploadID string) error
	// Size of an object; ErrNotFound when there is none.
	Size(ctx context.Context, key string) (int64, error)
	GetURL(key string) (string, time.Time)
	Put(ctx context.Context, key string, body []byte) error
	Get(ctx context.Context, key string) (io.ReadCloser, error)
	Delete(ctx context.Context, key string) error
}

// Config for S3. Internal is how the API reaches the store (http://haryx-seaweedfs:8333);
// Public is the address in the URLs clients get (https://files.haryx.wecoap.com).
type Config struct {
	Internal, Public     string
	Bucket, Region       string
	AccessKey, SecretKey string
	// URLTTL: how long a presigned URL works.
	URLTTL time.Duration
}

// S3 signs requests with Signature V4 and talks path-style (`<endpoint>/<bucket>/<key>`).
type S3 struct {
	cfg              Config
	internal, public *url.URL
	client           *http.Client
	now              func() time.Time
}

// New checks the config. It does not contact the store.
func New(cfg Config) (*S3, error) {
	in, err := url.Parse(cfg.Internal)
	if err != nil || in.Host == "" {
		return nil, fmt.Errorf("objstore: bad internal endpoint %q", cfg.Internal)
	}
	pub, err := url.Parse(cfg.Public)
	if err != nil || pub.Host == "" {
		return nil, fmt.Errorf("objstore: bad public endpoint %q", cfg.Public)
	}
	if cfg.Bucket == "" || cfg.AccessKey == "" || cfg.SecretKey == "" {
		return nil, errors.New("objstore: bucket, access key and secret key are required")
	}
	if cfg.Region == "" {
		cfg.Region = "us-east-1"
	}
	if cfg.URLTTL == 0 {
		cfg.URLTTL = time.Hour
	}
	return &S3{cfg: cfg, internal: in, public: pub, client: &http.Client{Timeout: 5 * time.Minute}, now: time.Now}, nil
}

// EnsureBucket creates the bucket if it is missing.
func (s *S3) EnsureBucket(ctx context.Context) error {
	u := s.presign(http.MethodPut, s.internal, "", nil, nil, s.now())
	res, err := s.do(ctx, http.MethodPut, u, nil)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode == http.StatusOK || res.StatusCode == http.StatusConflict {
		return nil
	}
	return statusError("create bucket", res)
}

func (s *S3) CreateUpload(ctx context.Context, key string) (string, error) {
	u := s.presign(http.MethodPost, s.internal, key, url.Values{"uploads": {""}}, nil, s.now())
	res, err := s.do(ctx, http.MethodPost, u, nil)
	if err != nil {
		return "", err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return "", statusError("create upload", res)
	}
	var out struct {
		UploadID string `xml:"UploadId"`
	}
	if err := xml.NewDecoder(res.Body).Decode(&out); err != nil || out.UploadID == "" {
		return "", fmt.Errorf("objstore: create upload: bad response: %v", err)
	}
	return out.UploadID, nil
}

func (s *S3) PartURL(key, uploadID string, number int, size int64) (string, time.Time) {
	now := s.now()
	q := url.Values{"partNumber": {strconv.Itoa(number)}, "uploadId": {uploadID}}
	h := map[string]string{"content-length": strconv.FormatInt(size, 10)}
	return s.presign(http.MethodPut, s.public, key, q, h, now), now.Add(s.cfg.URLTTL)
}

func (s *S3) CompleteUpload(ctx context.Context, key, uploadID string, parts []Part) error {
	type xmlPart struct {
		PartNumber int
		ETag       string
	}
	body := struct {
		XMLName xml.Name  `xml:"CompleteMultipartUpload"`
		Parts   []xmlPart `xml:"Part"`
	}{}
	for _, p := range parts {
		body.Parts = append(body.Parts, xmlPart{p.Number, p.ETag})
	}
	payload, _ := xml.Marshal(body)
	u := s.presign(http.MethodPost, s.internal, key, url.Values{"uploadId": {uploadID}}, nil, s.now())
	res, err := s.do(ctx, http.MethodPost, u, payload)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	data, _ := io.ReadAll(io.LimitReader(res.Body, 64<<10))
	// A 200 can still carry an <Error> (S3 reports late failures that way).
	if res.StatusCode == http.StatusNotFound || bytes.Contains(data, []byte("NoSuchUpload")) {
		return ErrNotFound
	}
	if res.StatusCode != http.StatusOK || bytes.Contains(data, []byte("<Error>")) {
		return fmt.Errorf("objstore: complete upload: %d %s", res.StatusCode, truncate(data))
	}
	return nil
}

func (s *S3) AbortUpload(ctx context.Context, key, uploadID string) error {
	u := s.presign(http.MethodDelete, s.internal, key, url.Values{"uploadId": {uploadID}}, nil, s.now())
	res, err := s.do(ctx, http.MethodDelete, u, nil)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode/100 == 2 || res.StatusCode == http.StatusNotFound {
		return nil
	}
	return statusError("abort upload", res)
}

func (s *S3) Size(ctx context.Context, key string) (int64, error) {
	u := s.presign(http.MethodHead, s.internal, key, nil, nil, s.now())
	res, err := s.do(ctx, http.MethodHead, u, nil)
	if err != nil {
		return 0, err
	}
	res.Body.Close()
	switch {
	case res.StatusCode == http.StatusNotFound:
		return 0, ErrNotFound
	case res.StatusCode != http.StatusOK:
		return 0, statusError("head", res)
	}
	return res.ContentLength, nil
}

func (s *S3) GetURL(key string) (string, time.Time) {
	now := s.now()
	return s.presign(http.MethodGet, s.public, key, nil, nil, now), now.Add(s.cfg.URLTTL)
}

func (s *S3) Put(ctx context.Context, key string, body []byte) error {
	u := s.presign(http.MethodPut, s.internal, key, nil, nil, s.now())
	res, err := s.do(ctx, http.MethodPut, u, body)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return statusError("put", res)
	}
	return nil
}

func (s *S3) Get(ctx context.Context, key string) (io.ReadCloser, error) {
	u := s.presign(http.MethodGet, s.internal, key, nil, nil, s.now())
	res, err := s.do(ctx, http.MethodGet, u, nil)
	if err != nil {
		return nil, err
	}
	if res.StatusCode == http.StatusNotFound {
		res.Body.Close()
		return nil, ErrNotFound
	}
	if res.StatusCode != http.StatusOK {
		defer res.Body.Close()
		return nil, statusError("get", res)
	}
	return res.Body, nil
}

func (s *S3) Delete(ctx context.Context, key string) error {
	u := s.presign(http.MethodDelete, s.internal, key, nil, nil, s.now())
	res, err := s.do(ctx, http.MethodDelete, u, nil)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode/100 == 2 || res.StatusCode == http.StatusNotFound {
		return nil
	}
	return statusError("delete", res)
}

func (s *S3) do(ctx context.Context, method, u string, body []byte) (*http.Response, error) {
	var r io.Reader
	if body != nil {
		r = bytes.NewReader(body)
	}
	req, err := http.NewRequestWithContext(ctx, method, u, r)
	if err != nil {
		return nil, err
	}
	res, err := s.client.Do(req)
	if err != nil {
		return nil, fmt.Errorf("objstore: %s: %w", method, err)
	}
	return res, nil
}

// presign returns a Signature V4 query-string URL for `method` on `<base>/<bucket>/<key>`
// (the bucket itself when key is ""). signed holds extra headers the request must carry exactly
// (lowercase names); host is always signed.
func (s *S3) presign(method string, base *url.URL, key string, query url.Values, signed map[string]string, now time.Time) string {
	now = now.UTC()
	date, stamp := now.Format("20060102"), now.Format("20060102T150405Z")
	scope := date + "/" + s.cfg.Region + "/s3/aws4_request"

	path := strings.TrimSuffix(base.Path, "/")
	for _, seg := range []string{s.cfg.Bucket, key} {
		if seg != "" {
			path += "/" + seg
		}
	}
	headers := map[string]string{"host": base.Host}
	for k, v := range signed {
		headers[k] = v
	}
	names := make([]string, 0, len(headers))
	for k := range headers {
		names = append(names, k)
	}
	sort.Strings(names)

	q := url.Values{}
	for k, v := range query {
		q[k] = v
	}
	q.Set("X-Amz-Algorithm", "AWS4-HMAC-SHA256")
	q.Set("X-Amz-Credential", s.cfg.AccessKey+"/"+scope)
	q.Set("X-Amz-Date", stamp)
	q.Set("X-Amz-Expires", strconv.Itoa(int(s.cfg.URLTTL/time.Second)))
	q.Set("X-Amz-SignedHeaders", strings.Join(names, ";"))

	var canonHeaders strings.Builder
	for _, k := range names {
		canonHeaders.WriteString(k + ":" + strings.TrimSpace(headers[k]) + "\n")
	}
	canonQuery := canonicalQuery(q)
	canonical := strings.Join([]string{
		method, encodePath(path), canonQuery, canonHeaders.String(),
		strings.Join(names, ";"), "UNSIGNED-PAYLOAD",
	}, "\n")
	sum := sha256.Sum256([]byte(canonical))
	toSign := "AWS4-HMAC-SHA256\n" + stamp + "\n" + scope + "\n" + hex.EncodeToString(sum[:])

	k := hmacSHA256([]byte("AWS4"+s.cfg.SecretKey), date)
	k = hmacSHA256(k, s.cfg.Region)
	k = hmacSHA256(k, "s3")
	k = hmacSHA256(k, "aws4_request")
	sig := hex.EncodeToString(hmacSHA256(k, toSign))

	return base.Scheme + "://" + base.Host + encodePath(path) + "?" + canonQuery + "&X-Amz-Signature=" + sig
}

func hmacSHA256(key []byte, data string) []byte {
	m := hmac.New(sha256.New, key)
	m.Write([]byte(data))
	return m.Sum(nil)
}

// uriEncode is RFC 3986 encoding as Signature V4 wants it: only A-Z a-z 0-9 - _ . ~ stay.
func uriEncode(s string, keepSlash bool) string {
	var b strings.Builder
	for i := 0; i < len(s); i++ {
		c := s[i]
		switch {
		case 'A' <= c && c <= 'Z', 'a' <= c && c <= 'z', '0' <= c && c <= '9', c == '-', c == '_', c == '.', c == '~':
			b.WriteByte(c)
		case c == '/' && keepSlash:
			b.WriteByte(c)
		default:
			fmt.Fprintf(&b, "%%%02X", c)
		}
	}
	return b.String()
}

func encodePath(p string) string { return uriEncode(p, true) }

func canonicalQuery(q url.Values) string {
	keys := make([]string, 0, len(q))
	for k := range q {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	parts := make([]string, 0, len(keys))
	for _, k := range keys {
		vs := append([]string(nil), q[k]...)
		sort.Strings(vs)
		for _, v := range vs {
			parts = append(parts, uriEncode(k, false)+"="+uriEncode(v, false))
		}
	}
	return strings.Join(parts, "&")
}

func statusError(what string, res *http.Response) error {
	data, _ := io.ReadAll(io.LimitReader(res.Body, 4<<10))
	return fmt.Errorf("objstore: %s: %d %s", what, res.StatusCode, truncate(data))
}

func truncate(b []byte) string {
	if len(b) > 300 {
		b = b[:300]
	}
	return string(b)
}
