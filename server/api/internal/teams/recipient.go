package teams

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"net/http"
	"regexp"

	"github.com/jackc/pgx/v5"

	"github.com/conghai20/haryx/server/api/internal/auth"
	"github.com/conghai20/haryx/server/api/internal/web"
)

// An age X25519 recipient: "age1" and 58 bech32 characters.
var recipientRE = regexp.MustCompile(`^age1[qpzry9x8gf2tvdw0s3jn54khce6mua7l]{58}$`)

var fingerprintRE = regexp.MustCompile(`^[0-9a-f]{4} [0-9a-f]{4} [0-9a-f]{4} [0-9a-f]{4}$`)

// Fingerprint is the first 16 hex characters of SHA-256 over the recipient string, as four groups
// of four separated by spaces (Contract, "Crypto").
func Fingerprint(recipient string) string {
	sum := sha256.Sum256([]byte(recipient))
	h := hex.EncodeToString(sum[:8])
	return h[0:4] + " " + h[4:8] + " " + h[8:12] + " " + h[12:16]
}

// Recipient is the caller's published recipient.
type Recipient struct {
	Recipient   string `json:"recipient"`
	Fingerprint string `json:"fingerprint"`
}

// putRecipient publishes the caller's recipient. Replacing it with a different one deletes every
// share and team key addressed to the caller: they are sealed to the old key and can no longer
// be opened. The same recipient again changes nothing.
func (h *handler) putRecipient(w http.ResponseWriter, r *http.Request, user auth.User) {
	var in Recipient
	if !readJSON(w, r, &in) {
		return
	}
	if !recipientRE.MatchString(in.Recipient) {
		web.Error(w, http.StatusBadRequest, "invalid_recipient")
		return
	}
	// The server stores the client's fingerprint as sent (Contract, "Crypto"): clients recompute
	// it from the recipient and show a mismatch, which is how a swapped recipient shows. Only its
	// shape is checked here.
	if !fingerprintRE.MatchString(in.Fingerprint) {
		web.Error(w, http.StatusBadRequest, "invalid_fingerprint")
		return
	}
	err := pgx.BeginFunc(r.Context(), h.pool, func(tx pgx.Tx) error {
		return replaceRecipient(r.Context(), tx, user.ID, in)
	})
	switch _, constraint := pgCode(err); {
	case err == nil:
		noContent(w)
	case constraint == "consent_required": // withdrawn while this request was in flight
		web.Error(w, http.StatusForbidden, "consent_required")
	default:
		web.InternalError(w, "put recipient", err)
	}
}

func replaceRecipient(ctx context.Context, tx pgx.Tx, user string, in Recipient) error {
	var old string
	err := tx.QueryRow(ctx, `select recipient from user_recipients where user_id = $1 for update`,
		user).Scan(&old)
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return err
	}
	if err == nil && old != in.Recipient {
		if _, err := tx.Exec(ctx, `delete from team_shares where member_id = $1`, user); err != nil {
			return err
		}
		if _, err := tx.Exec(ctx, `delete from team_keys where user_id = $1`, user); err != nil {
			return err
		}
	}
	_, err = tx.Exec(ctx, `insert into user_recipients (user_id, recipient, fingerprint)
		values ($1, $2, $3)
		on conflict (user_id) do update set recipient = excluded.recipient,
			fingerprint = excluded.fingerprint, updated_at = now()
		where (user_recipients.recipient, user_recipients.fingerprint) <> (excluded.recipient, excluded.fingerprint)`, user, in.Recipient, in.Fingerprint)
	return err
}
