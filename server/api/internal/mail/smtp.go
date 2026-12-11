// Package mail sends HaryX's account mail: the welcome, a new sign-in, a sign-in's first upload, a
// machine signed out from the web, receipts for a withdrawn consent or a sync reset, the privacy
// policy notice, release mail (opt-in), and the warnings before an idle account is deleted.
// Requests and the hourly sweep only queue mail in mail_outbox; Run sends it, so a slow or down
// mail server never slows or fails a request.
package mail

import (
	"bytes"
	"context"
	"crypto/rand"
	"crypto/tls"
	"encoding/hex"
	"errors"
	"fmt"
	"mime"
	"mime/quotedprintable"
	"net"
	"net/mail"
	"net/smtp"
	"os"
	"strconv"
	"strings"
	"time"
)

// sendTimeout bounds one message, from dial to QUIT.
const sendTimeout = 30 * time.Second

// Message is one mail to one address. Subject and Body are plain text. Unsubscribe, set on opt-in
// mail only, is its one-click unsubscribe URL (RFC 8058).
type Message struct {
	To          string
	Subject     string
	Body        string
	Unsubscribe string
}

// Sender delivers a Message.
type Sender interface {
	Send(ctx context.Context, m Message) error
}

// SMTP sends through an authenticated submission server with STARTTLS (mail.wecoap.com:587).
type SMTP struct {
	Addr     string // host:port
	Username string
	Password string
	From     mail.Address
}

// FromEnv reads the SMTP settings deploy/compose.yaml sets: HARYX_SMTP_HOST, HARYX_SMTP_PORT
// (default 587), HARYX_SMTP_USER, HARYX_SMTP_PASSWORD and HARYX_MAIL_FROM (default
// no-reply@wecoap.com). With no host it returns nil and no error: mail is off.
func FromEnv() (*SMTP, error) {
	host := os.Getenv("HARYX_SMTP_HOST")
	if host == "" {
		return nil, nil
	}
	port := os.Getenv("HARYX_SMTP_PORT")
	if port == "" {
		port = "587"
	}
	if n, err := strconv.Atoi(port); err != nil || n < 1 || n > 65535 {
		return nil, fmt.Errorf("HARYX_SMTP_PORT %q is not a port", port)
	}
	user, password := os.Getenv("HARYX_SMTP_USER"), os.Getenv("HARYX_SMTP_PASSWORD")
	if user == "" || password == "" {
		return nil, errors.New("HARYX_SMTP_HOST is set without HARYX_SMTP_USER and HARYX_SMTP_PASSWORD")
	}
	fromText := os.Getenv("HARYX_MAIL_FROM")
	if fromText == "" {
		fromText = "HaryX <no-reply@wecoap.com>"
	}
	from, err := mail.ParseAddress(fromText)
	if err != nil {
		return nil, fmt.Errorf("HARYX_MAIL_FROM: %w", err)
	}
	return &SMTP{Addr: net.JoinHostPort(host, port), Username: user, Password: password, From: *from}, nil
}

// Send delivers m. It refuses to authenticate without TLS: the server must offer STARTTLS.
func (s *SMTP) Send(ctx context.Context, m Message) error {
	ctx, cancel := context.WithTimeout(ctx, sendTimeout)
	defer cancel()
	conn, err := (&net.Dialer{}).DialContext(ctx, "tcp", s.Addr)
	if err != nil {
		return fmt.Errorf("dial %s: %w", s.Addr, err)
	}
	deadline, _ := ctx.Deadline()
	if err := conn.SetDeadline(deadline); err != nil {
		conn.Close()
		return err
	}
	host, _, _ := net.SplitHostPort(s.Addr)
	c, err := smtp.NewClient(conn, host)
	if err != nil {
		conn.Close()
		return fmt.Errorf("smtp hello: %w", err)
	}
	defer c.Close()
	if ok, _ := c.Extension("STARTTLS"); !ok {
		return errors.New("smtp server offers no STARTTLS")
	}
	if err := c.StartTLS(&tls.Config{ServerName: host, MinVersion: tls.VersionTLS12}); err != nil {
		return fmt.Errorf("starttls: %w", err)
	}
	if err := c.Auth(smtp.PlainAuth("", s.Username, s.Password, host)); err != nil {
		return fmt.Errorf("smtp auth: %w", err)
	}
	if err := c.Mail(s.From.Address); err != nil {
		return fmt.Errorf("smtp MAIL FROM: %w", err)
	}
	// The error from RCPT may quote the address: it is not wrapped, so it never reaches a log.
	if err := c.Rcpt(m.To); err != nil {
		return errors.New("smtp RCPT TO refused")
	}
	w, err := c.Data()
	if err != nil {
		return fmt.Errorf("smtp DATA: %w", err)
	}
	raw, err := compose(s.From, m, time.Now())
	if err != nil {
		return err
	}
	if _, err := w.Write(raw); err != nil {
		return fmt.Errorf("smtp write: %w", err)
	}
	if err := w.Close(); err != nil {
		return fmt.Errorf("smtp end of data: %w", err)
	}
	return c.Quit()
}

// compose renders m as an RFC 5322 message: UTF-8 plain text, quoted-printable. The address and
// subject never hold CR or LF (the address is checked by auth and users_email_check, the subject
// comes from messages.go), and are refused here if they do, so no header can be injected. The
// unsubscribe URL is built from configuration and a hex token, and may hold no break or angle.
func compose(from mail.Address, m Message, now time.Time) ([]byte, error) {
	if strings.ContainsAny(m.To+m.Subject+m.Unsubscribe, "\r\n") || strings.ContainsAny(m.Unsubscribe, "<> ") {
		return nil, errors.New("mail header holds a line break or an angle bracket")
	}
	to, err := mail.ParseAddress(m.To)
	if err != nil {
		// Not wrapped: the parse error quotes the address.
		return nil, errors.New("recipient is not an address")
	}
	id := make([]byte, 16)
	if _, err := rand.Read(id); err != nil {
		return nil, err
	}
	domain := from.Address[strings.LastIndexByte(from.Address, '@')+1:]

	var b bytes.Buffer
	fmt.Fprintf(&b, "From: %s\r\n", from.String())
	fmt.Fprintf(&b, "To: %s\r\n", to.String())
	fmt.Fprintf(&b, "Subject: %s\r\n", mime.QEncoding.Encode("utf-8", m.Subject))
	fmt.Fprintf(&b, "Date: %s\r\n", now.Format(time.RFC1123Z))
	fmt.Fprintf(&b, "Message-ID: <%s@%s>\r\n", hex.EncodeToString(id), domain)
	b.WriteString("Auto-Submitted: auto-generated\r\n")
	if m.Unsubscribe != "" {
		fmt.Fprintf(&b, "List-Unsubscribe: <%s>\r\n", m.Unsubscribe)
		b.WriteString("List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n")
	}
	b.WriteString("MIME-Version: 1.0\r\n")
	b.WriteString("Content-Type: text/plain; charset=utf-8\r\n")
	b.WriteString("Content-Transfer-Encoding: quoted-printable\r\n\r\n")
	qp := quotedprintable.NewWriter(&b)
	if _, err := qp.Write([]byte(strings.ReplaceAll(m.Body, "\n", "\r\n"))); err != nil {
		return nil, err
	}
	if err := qp.Close(); err != nil {
		return nil, err
	}
	return b.Bytes(), nil
}
