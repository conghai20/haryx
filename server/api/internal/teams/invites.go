package teams

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base32"
	"encoding/hex"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"net/mail"
	"net/url"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/conghai20/haryx/server/api/internal/auth"
	mailer "github.com/conghai20/haryx/server/api/internal/mail"
	"github.com/conghai20/haryx/server/api/internal/web"
)

// Invite limits (Contract: POST /teams/{team}/invites).
const (
	defaultDays = 7
	maxDays     = 30
	defaultUses = 10
	maxUses     = 50
	maxEmailLen = 254
	codeBytes   = 16 // 128 bits
)

// codeEncoding is lowercase base32 without padding: 26 characters of [a-z2-7], safe in a URL path.
var codeEncoding = base32.NewEncoding("abcdefghijklmnopqrstuvwxyz234567").WithPadding(base32.NoPadding)

// NewInvite is the answer to POST /teams/{team}/invites, the only time the code is shown. An
// email invite has no code: its link carries the invite id.
type NewInvite struct {
	InviteID  string    `json:"inviteId"`
	Code      *string   `json:"code"`
	Link      string    `json:"link"`
	Email     *string   `json:"email"`
	ExpiresAt time.Time `json:"expiresAt"`
	MaxUses   int       `json:"maxUses"`
	Uses      int       `json:"uses"`
	Emailed   bool      `json:"emailed"`
}

// newCode is a fresh 128-bit invite code.
func newCode() (string, error) {
	b := make([]byte, codeBytes)
	if _, err := rand.Read(b); err != nil {
		return "", err
	}
	return codeEncoding.EncodeToString(b), nil
}

// codeHash is what the server keeps of a code: SHA-256 hex of the code, lowercased so a code typed
// in capitals still matches.
func codeHash(code string) string {
	sum := sha256.Sum256([]byte(strings.ToLower(strings.TrimSpace(code))))
	return hex.EncodeToString(sum[:])
}

// codeLink and emailLink are the join links (Contract: "Invite link").
func codeLink(code string) string { return JoinBaseURL + "/" + url.PathEscape(code) }
func emailLink(invite string) string {
	return JoinBaseURL + "?invite=" + url.QueryEscape(invite)
}

// inviteInput is the request body, checked: email "" for a code invite.
type inviteInput struct {
	email string
	days  int
	uses  int
}

func readInvite(w http.ResponseWriter, r *http.Request) (inviteInput, bool) {
	var in struct {
		Email         *string
		ExpiresInDays *int
		MaxUses       *int
	}
	if !readJSON(w, r, &in) {
		return inviteInput{}, false
	}
	out := inviteInput{days: defaultDays, uses: defaultUses}
	if in.Email != nil && strings.TrimSpace(*in.Email) != "" {
		e := strings.TrimSpace(*in.Email)
		addr, err := mail.ParseAddress(e)
		if err != nil || addr.Address != e || addr.Name != "" || len(e) > maxEmailLen || strings.ContainsAny(e, "<>\r\n") {
			web.Error(w, http.StatusBadRequest, "invalid_email")
			return out, false
		}
		out.email, out.uses = e, 1
	}
	if in.ExpiresInDays != nil {
		if *in.ExpiresInDays < 1 || *in.ExpiresInDays > maxDays {
			web.Error(w, http.StatusBadRequest, "invalid_expiry")
			return out, false
		}
		out.days = *in.ExpiresInDays
	}
	if in.MaxUses != nil {
		if *in.MaxUses < 1 || *in.MaxUses > maxUses || (out.email != "" && *in.MaxUses != 1) {
			web.Error(w, http.StatusBadRequest, "invalid_max_uses")
			return out, false
		}
		out.uses = *in.MaxUses
	}
	return out, true
}

// invite creates a code invite or, with an email, an email invite, and mails the latter when SMTP
// is configured.
func (h *handler) invite(w http.ResponseWriter, r *http.Request, user, team string) {
	in, ok := readInvite(w, r)
	if !ok {
		return
	}
	var code, hash *string
	if in.email == "" {
		c, err := newCode()
		if err != nil {
			web.InternalError(w, "invite code", err)
			return
		}
		ch := codeHash(c)
		code, hash = &c, &ch
	}
	var email *string
	if in.email != "" {
		email = &in.email
	}
	out := NewInvite{Code: code, Email: email}
	var teamName, inviter string
	err := h.pool.QueryRow(r.Context(), `insert into team_invites
			(team_id, code_hash, by_email, email, invited_by, expires_at, max_uses, created_by)
		select $1, $3, $4, $5, m.label, now() + make_interval(days => $6), $7, $2
		from team_members m
		where m.team_id = $1 and m.user_id = $2 and m.status = 'active' and m.role = 'admin'
		returning invite_id::text, expires_at, max_uses, uses, invited_by,
			(select name from teams where team_id = $1)`,
		team, user, hash, email != nil, email, in.days, in.uses).
		Scan(&out.InviteID, &out.ExpiresAt, &out.MaxUses, &out.Uses, &inviter, &teamName)
	switch _, constraint := pgCode(err); {
	case errors.Is(err, pgx.ErrNoRows):
		if !denied(w, r, h.pool, team, user, true, "invite") {
			web.Error(w, http.StatusNotFound, "not_member")
		}
		return
	case constraint == "team_invites_limit":
		web.Error(w, http.StatusTooManyRequests, "invite_limit")
		return
	case err != nil:
		web.InternalError(w, "invite", err)
		return
	}
	if code != nil {
		out.Link = codeLink(*code)
	} else {
		out.Link = emailLink(out.InviteID)
		out.Emailed = h.sendInvite(r.Context(), in.email, teamName, inviter, out)
	}
	web.JSON(w, http.StatusCreated, out)
}

// sendInvite mails an email invite and reports whether it went. Failures are logged without the
// address.
func (h *handler) sendInvite(ctx context.Context, to, teamName, inviter string, inv NewInvite) bool {
	if h.mail == nil {
		return false
	}
	if err := h.mail.Send(ctx, InviteMessage(to, teamName, inviter, inv.Link, inv.ExpiresAt)); err != nil {
		slog.Warn("invite mail not sent", "invite", inv.InviteID, "err", err)
		return false
	}
	return true
}

// InviteMessage is the plain-text invite mail.
func InviteMessage(to, teamName, inviter, link string, expires time.Time) mailer.Message {
	body := fmt.Sprintf(`%s invited you to the team "%s" in HaryX.

HaryX lets a team's admins share Claude accounts with its members, end to end encrypted.

To join, sign in with this email address (%s) and open:

%s

The invite expires on %s. If you did not expect it, ignore this message: nothing happens unless
you open the link and sign in.

HaryX — https://haryx.wecoap.com
`, inviter, teamName, to, link, expires.UTC().Format("2 January 2006, 15:04 UTC"))
	return mailer.Message{
		To:      to,
		Subject: fmt.Sprintf(`%s invited you to "%s" in HaryX`, inviter, teamName),
		Body:    body,
	}
}

// revokeInvite closes an invite now and clears its email. It is kept, expired, so it still counts
// toward the team's invites of the day.
func (h *handler) revokeInvite(w http.ResponseWriter, r *http.Request, user, team string) {
	invite, ok := pathID(r, "invite")
	if !ok {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	}
	tag, err := h.pool.Exec(r.Context(), `update team_invites
		set expires_at = least(expires_at, now()), email = null
		where team_id = $1 and invite_id = $3 and `+adminCaller, team, user, invite)
	h.done(w, r, tag.RowsAffected(), err, team, user, "revoke invite")
}

// JoinResult is the answer to POST /teams/join.
type JoinResult struct {
	TeamID string `json:"teamId"`
	Name   string `json:"name"`
	Status string `json:"status"`
}

// errJoin carries a join refusal out of the transaction.
type errJoin struct {
	status int
	code   string
}

func (e errJoin) Error() string { return e.code }

// join makes the caller a pending member through a code or an email invite. An email invite is
// open only to a caller whose token carries that email, verified.
func (h *handler) join(w http.ResponseWriter, r *http.Request, user auth.User) {
	var in struct {
		Code     string
		InviteID string
		Label    string
	}
	if !readJSON(w, r, &in) {
		return
	}
	label, ok := cleanName(in.Label)
	if !ok {
		web.Error(w, http.StatusBadRequest, "invalid_label")
		return
	}
	byCode, byInvite := in.Code != "", in.InviteID != ""
	if byCode == byInvite || (byInvite && !uuidRE.MatchString(in.InviteID)) {
		web.Error(w, http.StatusNotFound, "invite_invalid")
		return
	}
	var out JoinResult
	err := pgx.BeginFunc(r.Context(), h.pool, func(tx pgx.Tx) error {
		var err error
		out, err = joinTx(r.Context(), tx, user, in.Code, strings.ToLower(in.InviteID), label)
		return err
	})
	var refused errJoin
	switch _, constraint := pgCode(err); {
	case err == nil:
		web.JSON(w, http.StatusOK, out)
	case errors.As(err, &refused):
		web.Error(w, refused.status, refused.code)
	case constraint == "team_members_limit":
		web.Error(w, http.StatusUnprocessableEntity, "limit")
	default:
		web.InternalError(w, "join team", err)
	}
}

func joinTx(ctx context.Context, tx pgx.Tx, user auth.User, code, invite, label string) (JoinResult, error) {
	var hash *string
	if code != "" {
		h := codeHash(code)
		hash = &h
	}
	email := ""
	if user.EmailVerified {
		email = user.Email
	}
	// The invite row is locked, so two joins at once cannot both take its last use.
	out := JoinResult{Status: "pending"}
	var inviteID string
	var byEmail bool
	err := tx.QueryRow(ctx, `select i.invite_id::text, i.by_email, t.team_id::text, t.name
		from team_invites i join teams t using (team_id)
		where i.expires_at > now() and i.uses < i.max_uses and (
			($1::text is not null and i.code_hash = $1)
			or ($2 <> '' and i.invite_id::text = $2 and i.by_email
				and $3 <> '' and lower(i.email) = lower($3)))
		for update of i`, hash, invite, email).Scan(&inviteID, &byEmail, &out.TeamID, &out.Name)
	if errors.Is(err, pgx.ErrNoRows) {
		return out, errJoin{http.StatusNotFound, "invite_invalid"}
	}
	if err != nil {
		return out, err
	}
	var member bool
	if err := tx.QueryRow(ctx, `select exists (select 1 from team_members where team_id = $1 and user_id = $2)`,
		out.TeamID, user.ID).Scan(&member); err != nil {
		return out, err
	}
	if member {
		return out, errJoin{http.StatusConflict, "already_member"}
	}
	var hasRecipient bool
	if err := tx.QueryRow(ctx, `select exists (select 1 from user_recipients where user_id = $1)`,
		user.ID).Scan(&hasRecipient); err != nil {
		return out, err
	}
	if !hasRecipient {
		return out, errJoin{http.StatusConflict, "no_recipient"}
	}
	if _, err := tx.Exec(ctx, `insert into team_members (team_id, user_id, role, label, status)
		values ($1, $2, 'member', $3, 'pending')`, out.TeamID, user.ID, label); err != nil {
		return out, err
	}
	// An accepted email invite forgets the address.
	_, err = tx.Exec(ctx, `update team_invites set uses = uses + 1,
			email = case when by_email then null else email end
		where invite_id = $1`, inviteID)
	return out, err
}
