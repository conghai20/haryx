package objstore

import (
	"net/url"
	"strings"
	"testing"
	"time"
)

// The AWS documentation's presigned GET example ("Authenticating Requests: Using Query
// Parameters"): virtual-host style there, so the bucket is in the host and the path is the key.
func TestPresignMatchesAWSExample(t *testing.T) {
	s, err := New(Config{
		Internal: "https://examplebucket.s3.amazonaws.com", Public: "https://examplebucket.s3.amazonaws.com",
		Bucket: "x", AccessKey: "AKIAIOSFODNN7EXAMPLE", SecretKey: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
		URLTTL: 86400 * time.Second,
	})
	if err != nil {
		t.Fatal(err)
	}
	s.cfg.Bucket = "" // path-style off for this vector: the path is "/test.txt"
	base, _ := url.Parse("https://examplebucket.s3.amazonaws.com")
	got := s.presign("GET", base, "test.txt", nil, nil, time.Date(2013, 5, 24, 0, 0, 0, 0, time.UTC))
	want := "aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"
	if !strings.HasSuffix(got, "X-Amz-Signature="+want) {
		t.Fatalf("signature mismatch: %s", got)
	}
}

func TestPartURLSignsLength(t *testing.T) {
	s, _ := New(Config{Internal: "http://seaweedfs:8333", Public: "https://files.example.com", Bucket: "b", AccessKey: "a", SecretKey: "s"})
	u, _ := s.PartURL("users/u/k", "up1", 3, 1234)
	for _, want := range []string{"https://files.example.com/b/users/u/k?", "partNumber=3", "uploadId=up1", "X-Amz-SignedHeaders=content-length%3Bhost"} {
		if !strings.Contains(u, want) {
			t.Fatalf("%s lacks %s", u, want)
		}
	}
}
