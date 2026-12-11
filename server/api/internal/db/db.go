// Package db is the API's Postgres: the pool, the embedded migrations, and revoked sessions.
package db

import (
	"context"
	"embed"
	"fmt"
	"io/fs"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

//go:embed migrations/*.sql
var migrations embed.FS

// Any constant works; it only has to be the same for every instance of the API.
const migrateLock = 0x68617279 // "hary"

// Open connects with the libpq variables (PGHOST, PGUSER, PGPASSWORD…) that compose sets.
func Open(ctx context.Context) (*pgxpool.Pool, error) {
	pool, err := pgxpool.New(ctx, "")
	if err != nil {
		return nil, fmt.Errorf("postgres config: %w", err)
	}
	return pool, nil
}

// Migrate applies, in name order, every migrations/*.sql not yet recorded in schema_migrations.
// All of them run in one transaction under an advisory lock: two instances starting together
// apply each file once, and a failing file leaves the schema as it was.
func Migrate(ctx context.Context, pool *pgxpool.Pool) error {
	return pgx.BeginFunc(ctx, pool, func(tx pgx.Tx) error {
		if _, err := tx.Exec(ctx, `select pg_advisory_xact_lock($1)`, migrateLock); err != nil {
			return fmt.Errorf("migration lock: %w", err)
		}
		if _, err := tx.Exec(ctx, `create table if not exists schema_migrations (
			name text primary key, applied_at timestamptz not null default now())`); err != nil {
			return fmt.Errorf("schema_migrations: %w", err)
		}
		files, err := fs.ReadDir(migrations, "migrations") // sorted by name
		if err != nil {
			return err
		}
		for _, f := range files {
			if err := apply(ctx, tx, f.Name()); err != nil {
				return err
			}
		}
		return nil
	})
}

func apply(ctx context.Context, tx pgx.Tx, name string) error {
	var done bool
	if err := tx.QueryRow(ctx, `select exists(select 1 from schema_migrations where name = $1)`, name).Scan(&done); err != nil {
		return fmt.Errorf("migration %s: %w", name, err)
	}
	if done {
		return nil
	}
	sql, err := migrations.ReadFile("migrations/" + name)
	if err != nil {
		return err
	}
	if _, err := tx.Exec(ctx, string(sql)); err != nil {
		return fmt.Errorf("migration %s: %w", name, err)
	}
	if _, err := tx.Exec(ctx, `insert into schema_migrations (name) values ($1)`, name); err != nil {
		return fmt.Errorf("migration %s: %w", name, err)
	}
	return nil
}

// Querier is what reads need: a pool, or a transaction when several reads must agree.
type Querier interface {
	Query(ctx context.Context, sql string, args ...any) (pgx.Rows, error)
}

// Store holds the queries that are not one feature's own.
type Store struct{ pool *pgxpool.Pool }

func NewStore(pool *pgxpool.Pool) *Store { return &Store{pool: pool} }

// IsRevoked reports whether a session was signed out from the web and its tokens may still be
// alive. It is auth.RevokedFunc.
func (s *Store) IsRevoked(ctx context.Context, sessionID string) (bool, error) {
	var revoked bool
	err := s.pool.QueryRow(ctx,
		`select exists(select 1 from revoked_sessions where session_id = $1 and until > now())`,
		sessionID).Scan(&revoked)
	return revoked, err
}

// Visit is one authenticated request, as TouchUser records it.
type Visit struct {
	UserID    string
	SessionID string
	Email     string // verified, or "" (stored as null)
	Locale    string // "vi" or "en"
	// IsMachine is true for haryx-cli, the apps and the CLI: their sessions are sign-ins of a
	// machine, and a new one is mailed about. The web's are not.
	IsMachine bool
}

// newSignInDelay gives a new machine time to send its first heartbeat, so the mail can name it.
const newSignInDelay = 2 * time.Minute

// TouchUser records a request from the user, in one statement:
//   - it creates their row on the first one, and queues the welcome mail;
//   - it moves last_seen at most once an hour after that, so a busy user costs no write per
//     request, and clears the deletion warnings of the idle stretch that ended;
//   - it keeps email and locale those of the latest token;
//   - it records a machine's session the first time it is seen, and queues the new sign-in mail
//     unless it is the user's first session (the welcome covers that one, and before 0006 HaryX
//     kept no sessions, so an existing user's first is not news either).
//
// Handlers run after it, so the row their foreign keys need always exists.
func (s *Store) TouchUser(ctx context.Context, v Visit) error {
	var email *string
	if v.Email != "" {
		email = &v.Email
	}
	locale := v.Locale
	if locale == "" {
		locale = "vi"
	}
	_, err := s.pool.Exec(ctx, `with u as (
			insert into users (user_id, email, locale) values ($1, $2, $3)
			on conflict (user_id) do update set
				last_seen = case when users.last_seen < now() - interval '1 hour' then now() else users.last_seen end,
				retention_warned = case when users.last_seen < now() - interval '1 hour' then 0 else users.retention_warned end,
				email = excluded.email,
				locale = excluded.locale
			where users.last_seen < now() - interval '1 hour'
				or users.email is distinct from excluded.email
				or users.locale is distinct from excluded.locale
			returning xmax = 0 as created
		), s as (
			insert into seen_sessions (session_id, user_id) select $4, $1 where $5
			on conflict (session_id) do nothing
			returning session_id
		)
		insert into mail_outbox (user_id, kind, data, send_after)
		select $1, 'welcome', '{}', now() from u where created
		union all
		select $1, 'new_sign_in', jsonb_build_object('sessionId', $4::text, 'at', now()), now() + $6::interval
		from s
		where not exists (select 1 from u where created)
			and exists (select 1 from seen_sessions o where o.user_id = $1)`,
		v.UserID, email, locale, v.SessionID, v.IsMachine && v.SessionID != "", newSignInDelay)
	return err
}

// Retention warnings: the deletion notices go out 30 and 7 days before an idle user is deleted.
const (
	warnFirst = 30 * 24 * time.Hour
	warnLast  = 7 * 24 * time.Hour
)

// QueueRetentionWarnings queues the deletion notice each idle user with an email is due, at most
// once per notice per idle stretch. A user already past the 7-day mark gets only that one.
func (s *Store) QueueRetentionWarnings(ctx context.Context, retention time.Duration) (int64, error) {
	tag, err := s.pool.Exec(ctx, `with due as (
			select user_id, case when last_seen < now() - $2::interval then 2 else 1 end as stage
			from users
			where email is not null and last_seen < now() - $1::interval
		), w as (
			update users u set retention_warned = d.stage from due d
			where u.user_id = d.user_id and d.stage > u.retention_warned
			returning u.user_id, d.stage
		)
		insert into mail_outbox (user_id, kind)
		select user_id, case stage when 2 then 'retention_7d' else 'retention_30d' end from w`,
		retention-warnFirst, retention-warnLast)
	return tag.RowsAffected(), err
}

// QueuePolicyNotices queues the "privacy policy changed" mail for every user with an email and a
// consent granted under an older version than `version`, once per version (users.policy_notified).
// Versions are ISO dates, which sort as text. It is a notice: nobody is asked to consent again.
func (s *Store) QueuePolicyNotices(ctx context.Context, version string) (int64, error) {
	tag, err := s.pool.Exec(ctx, `with due as (
			update users u set policy_notified = $1
			where u.email is not null and u.policy_notified is distinct from $1
				and exists (select 1 from consents c where c.user_id = u.user_id and c.granted and c.version < $1)
			returning u.user_id
		)
		insert into mail_outbox (user_id, kind, data)
		select user_id, 'policy_changed', jsonb_build_object('version', $1::text) from due`, version)
	return tag.RowsAffected(), err
}

// QueueReleaseMail records `tag` as the latest release and, when it replaces an earlier one,
// queues its mail for every user with an email and the mail_releases consent. The first call ever
// only records the tag, so a first deploy mails nobody about a release they already have.
func (s *Store) QueueReleaseMail(ctx context.Context, tag, url string) (int64, error) {
	res, err := s.pool.Exec(ctx, `with before as (
			select 1 from release_announced
		), changed as (
			insert into release_announced (tag) values ($1)
			on conflict (one) do update set tag = excluded.tag, at = now()
			where release_announced.tag <> excluded.tag
			returning 1
		)
		insert into mail_outbox (user_id, kind, data)
		select u.user_id, 'release', jsonb_build_object('tag', $1::text, 'url', $2::text)
		from users u join consents c on c.user_id = u.user_id and c.purpose = 'mail_releases' and c.granted
		where u.email is not null and exists (select 1 from changed) and exists (select 1 from before)`,
		tag, url)
	return res.RowsAffected(), err
}

// DeleteInactiveUsers deletes the users with no request for `retention`, and with them, through
// `on delete cascade`, everything HaryX holds about them.
func (s *Store) DeleteInactiveUsers(ctx context.Context, retention time.Duration) (int64, error) {
	tag, err := s.pool.Exec(ctx, `delete from users where last_seen < now() - $1::interval`, retention)
	return tag.RowsAffected(), err
}

// DeleteExpiredRevocations drops revocations past `until`: by then every token of that session
// has expired, and Keycloak refuses its refresh token.
func (s *Store) DeleteExpiredRevocations(ctx context.Context) (int64, error) {
	tag, err := s.pool.Exec(ctx, `delete from revoked_sessions where until <= now()`)
	return tag.RowsAffected(), err
}

// ClearInviteEmails drops the address from team invites that can no longer be accepted (expired
// or used up). HaryX keeps an invitee's email only while the invite is open.
func (s *Store) ClearInviteEmails(ctx context.Context) (int64, error) {
	tag, err := s.pool.Exec(ctx, `update team_invites set email = null
		where email is not null and (expires_at <= now() or uses >= max_uses)`)
	return tag.RowsAffected(), err
}
