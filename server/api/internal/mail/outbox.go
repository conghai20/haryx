package mail

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

const (
	pollEvery   = 30 * time.Second
	batchSize   = 20
	maxAttempts = 6
	// staleAfter drops mail that could not be sent for this long: a week-old "new sign-in" is
	// noise, and with mail off (no SMTP host) the outbox must not grow without end.
	staleAfter = 7 * 24 * time.Hour
)

// Outbox sends the queued mail.
type Outbox struct {
	Pool      *pgxpool.Pool
	Sender    Sender // nil: mail is off, and queued mail only expires
	Platform  string // the web platform's URL, ending in "/"
	API       string // the API's public URL, ending in "/": the unsubscribe link is under it
	Retention time.Duration
}

// Run sends due mail every pollEvery until ctx is done.
func (o *Outbox) Run(ctx context.Context) {
	ticker := time.NewTicker(pollEvery)
	defer ticker.Stop()
	for {
		if err := o.Once(ctx); err != nil && ctx.Err() == nil {
			slog.Error("mail outbox", "err", err)
		}
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
		}
	}
}

// Once drops stale mail and, with a Sender, sends one batch of due mail.
func (o *Outbox) Once(ctx context.Context) error {
	if _, err := o.Pool.Exec(ctx, `delete from mail_outbox where created_at < now() - $1::interval`, staleAfter); err != nil {
		return fmt.Errorf("drop stale mail: %w", err)
	}
	if o.Sender == nil {
		return nil
	}
	for range batchSize {
		sent, err := o.sendOne(ctx)
		if err != nil || !sent {
			return err
		}
	}
	return nil
}

// queued is one due row, with what the mail needs from its user.
type queued struct {
	id        int64
	kind      string
	data      []byte
	attempts  int
	email     *string
	locale    string
	lastSeen  time.Time
	warned    int
	machine   *string
	machineOS *string
	token     string // users.unsubscribe_token
	releases  bool   // the mail_releases consent is granted now
}

// sendOne sends the oldest due mail, holding its row locked so a second API instance skips it.
// It reports false when nothing is due.
func (o *Outbox) sendOne(ctx context.Context) (bool, error) {
	tx, err := o.Pool.Begin(ctx)
	if err != nil {
		return false, err
	}
	defer tx.Rollback(ctx) //nolint:errcheck // a no-op after Commit
	var q queued
	err = tx.QueryRow(ctx, `select o.id, o.kind, o.data, o.attempts, u.email, u.locale, u.last_seen,
			u.retention_warned, m.name, m.os, u.unsubscribe_token,
			exists(select 1 from consents c where c.user_id = o.user_id and c.purpose = 'mail_releases' and c.granted)
		from mail_outbox o
		join users u using (user_id)
		left join machines m on m.user_id = o.user_id and m.session_id = o.data->>'sessionId'
		where o.send_after <= now()
		order by o.send_after, o.id
		limit 1
		for update of o skip locked`).Scan(&q.id, &q.kind, &q.data, &q.attempts, &q.email, &q.locale,
		&q.lastSeen, &q.warned, &q.machine, &q.machineOS, &q.token, &q.releases)
	if errors.Is(err, pgx.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("next mail: %w", err)
	}

	msg, ok, err := o.message(q)
	if err == nil && ok {
		err = o.Sender.Send(ctx, msg)
	}
	switch {
	case err == nil:
		// Sent, or nothing to send: no address, or a deletion warning the user's return made moot.
		_, err = tx.Exec(ctx, `delete from mail_outbox where id = $1`, q.id)
	case q.attempts+1 >= maxAttempts:
		slog.Error("mail dropped", "id", q.id, "kind", q.kind, "err", err)
		_, err = tx.Exec(ctx, `delete from mail_outbox where id = $1`, q.id)
	default:
		slog.Warn("mail not sent, will retry", "id", q.id, "kind", q.kind, "attempt", q.attempts+1, "err", err)
		retryIn := time.Duration(1<<q.attempts) * time.Minute
		_, err = tx.Exec(ctx, `update mail_outbox set attempts = attempts + 1, send_after = now() + $2::interval
			where id = $1`, q.id, retryIn)
	}
	if err != nil {
		return false, fmt.Errorf("settle mail %d: %w", q.id, err)
	}
	return true, tx.Commit(ctx)
}

// message is q's mail, or false when there is none to send.
func (o *Outbox) message(q queued) (Message, bool, error) {
	if q.email == nil {
		return Message{}, false, nil
	}
	var data struct {
		Name    string    `json:"name"`
		OS      string    `json:"os"`
		At      time.Time `json:"at"`
		Purpose string    `json:"purpose"`
		Source  string    `json:"source"`
		Version string    `json:"version"`
		Tag     string    `json:"tag"`
		URL     string    `json:"url"`
	}
	if err := json.Unmarshal(q.data, &data); err != nil {
		return Message{}, false, fmt.Errorf("mail %d data: %w", q.id, err)
	}
	f := Facts{
		Platform: o.Platform, Machine: data.Name, OS: data.OS, At: data.At, Purpose: data.Purpose,
		Source: data.Source, Version: data.Version, Tag: data.Tag, ReleaseURL: data.URL,
	}
	switch q.kind {
	case KindNewSignIn, KindFirstUpload, KindSyncReset:
		// Named by the session's machine row, which needs the machines consent.
		if q.machine != nil {
			f.Machine, f.OS = *q.machine, deref(q.machineOS)
		}
	case KindRelease:
		if !q.releases {
			return Message{}, false, nil // unsubscribed since it was queued
		}
		f.Unsubscribe = o.API + "mail/unsubscribe?t=" + q.token
	case KindRetention30d, KindRetention7d:
		stage := map[string]int{KindRetention30d: 1, KindRetention7d: 2}[q.kind]
		if q.warned < stage {
			return Message{}, false, nil // they came back since it was queued
		}
		f.DeleteOn = q.lastSeen.Add(o.Retention)
	}
	msg, err := Render(q.kind, q.locale, *q.email, f)
	msg.Unsubscribe = f.Unsubscribe
	return msg, err == nil, err
}

func deref(s *string) string {
	if s == nil {
		return ""
	}
	return *s
}
