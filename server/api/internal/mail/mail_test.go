package mail

import (
	"context"
	"net/mail"
	"strings"
	"testing"
	"time"
)

func TestFromEnv(t *testing.T) {
	set := func(host, port, user, password, from string) {
		t.Setenv("HARYX_SMTP_HOST", host)
		t.Setenv("HARYX_SMTP_PORT", port)
		t.Setenv("HARYX_SMTP_USER", user)
		t.Setenv("HARYX_SMTP_PASSWORD", password)
		t.Setenv("HARYX_SMTP_FROM", from)
	}
	set("", "587", "u", "p", "no-reply@wecoap.com")
	if s, err := FromEnv(); s != nil || err != nil {
		t.Fatalf("no host: %v %v, want mail off", s, err)
	}
	set("mail.wecoap.com", "587", "u", "p", "HaryX <no-reply@wecoap.com>")
	s, err := FromEnv()
	if err != nil || s == nil || s.Addr != "mail.wecoap.com:587" || s.From.Address != "no-reply@wecoap.com" {
		t.Fatalf("full env: %+v %v", s, err)
	}
	set("mail.wecoap.com", "smtp", "u", "p", "no-reply@wecoap.com")
	if _, err := FromEnv(); err == nil {
		t.Fatal("a bad port passed")
	}
	set("mail.wecoap.com", "587", "u", "p", "not an address")
	if _, err := FromEnv(); err == nil {
		t.Fatal("a bad from passed")
	}
}

func TestCompose(t *testing.T) {
	from := mail.Address{Name: "HaryX", Address: "no-reply@wecoap.com"}
	raw, err := compose(from, Message{To: "an@example.com", Subject: "Join \"Đội\" on HaryX", Body: "line one\nline two"}, time.Unix(0, 0))
	if err != nil {
		t.Fatal(err)
	}
	s := string(raw)
	for _, want := range []string{"To: <an@example.com>\r\n", "Subject: =?utf-8?q?", "@wecoap.com>\r\n", "line one\r\nline two"} {
		if !strings.Contains(s, want) {
			t.Errorf("no %q in %s", want, s)
		}
	}
	for _, m := range []Message{
		{To: "an@example.com\r\nBcc: x@y.z", Subject: "s"},
		{To: "an@example.com", Subject: "s\nBcc: x@y.z"},
		{To: "not an address", Subject: "s"},
	} {
		if _, err := compose(from, m, time.Now()); err == nil {
			t.Errorf("composed %+v", m)
		} else if strings.Contains(err.Error(), "example.com") {
			t.Errorf("the error names the address: %v", err)
		}
	}
}

func TestSendFailsWithoutServer(t *testing.T) {
	s := &SMTP{Addr: "127.0.0.1:1", Username: "u", Password: "p", From: mail.Address{Address: "no-reply@wecoap.com"}}
	if err := s.Send(context.Background(), Message{To: "an@example.com", Subject: "s", Body: "b"}); err == nil {
		t.Fatal("sent with nothing listening")
	}
}
