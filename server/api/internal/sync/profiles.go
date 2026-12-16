package sync

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"log/slog"
	"net/http"
	"regexp"
	"sort"
	"strconv"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"

	"github.com/conghai20/haryx/server/api/internal/db"
	"github.com/conghai20/haryx/server/api/internal/objstore"
	"github.com/conghai20/haryx/server/api/internal/web"
)

// Profile files live in the object store (internal/objstore) at users/<user>/<name>; Postgres
// keeps which a user has and their size (profile_files). A file is uploaded in parts straight to
// the store with presigned URLs, and downloaded the same way. The 10-per-user cap is the
// profile_files_limit trigger.
const (
	// maxProfileBytes is the largest stored (encrypted) profile file, as profile_files_size_check
	// and the CLI's MAX_BYTES.
	maxProfileBytes = 1 << 30
	// partSize is every part's size but the last. maxParts covers maxProfileBytes plus slack for
	// the encryption's overhead.
	partSize = 64 << 20
	maxParts = maxProfileBytes/partSize + 4
	// legacyMaxBytes bounds the old single-request PUT, kept for clients before 0.5.3.
	legacyMaxBytes = 10 << 20
)

// profileName is an HMAC of the profile's name made with the sync key: lowercase hex, at most 64.
var profileName = regexp.MustCompile(`^[0-9a-f]{1,64}$`)

var uploadID = regexp.MustCompile(`^[A-Za-z0-9._~=+/-]{1,256}$`)

// Profile describes a stored profile file. Field order matches the queries below.
type Profile struct {
	Name      string    `json:"name"`
	Bytes     int64     `json:"bytes"`
	UpdatedAt time.Time `json:"updatedAt"`
}

func objectKey(user, name string) string { return "users/" + user + "/" + name }

// profileFile is the request's {name}, or "" after answering 400.
func profileFile(w http.ResponseWriter, r *http.Request) string {
	name := r.PathValue("name")
	if !profileName.MatchString(name) {
		web.Error(w, http.StatusBadRequest, "invalid_name")
		return ""
	}
	return name
}

// Profiles describes the user's profile files.
func Profiles(ctx context.Context, q db.Querier, user string) ([]Profile, error) {
	rows, _ := q.Query(ctx, `select name_hmac, bytes, updated_at
		from profile_files where user_id = $1 order by name_hmac`, user)
	return pgx.CollectRows(rows, pgx.RowToStructByPos[Profile])
}

func (h *handler) listProfiles(w http.ResponseWriter, r *http.Request, user string) {
	list, err := Profiles(r.Context(), h.pool, user)
	if err != nil {
		web.InternalError(w, "list profiles", err)
		return
	}
	web.JSON(w, http.StatusOK, list)
}

// record notes a stored file in profile_files (and the first-upload mail), and answers. On the
// per-user limit the object just stored is removed again.
func (h *handler) record(w http.ResponseWriter, r *http.Request, user, name string, size int64) {
	rows, _ := h.pool.Query(r.Context(), `with w as (
			insert into profile_files (user_id, name_hmac, bytes)
			values ($1, $2, $3)
			on conflict (user_id, name_hmac) do update set bytes = excluded.bytes, updated_at = now()
			returning name_hmac, bytes, updated_at
		)`+firstUpload(4)+` select name_hmac, bytes, updated_at from w`, user, name, size, session(r))
	profile, err := pgx.CollectExactlyOneRow(rows, pgx.RowToStructByPos[Profile])
	switch _, constraint := pgCode(err); {
	case err == nil:
		web.JSON(w, http.StatusOK, profile)
	case constraint == "profile_files_limit":
		h.dropObject(r.Context(), user, name)
		web.Error(w, http.StatusUnprocessableEntity, "profile_limit")
	case constraint == "consent_required": // withdrawn while this request was in flight
		h.dropObject(r.Context(), user, name)
		web.Error(w, http.StatusForbidden, "consent_required")
	default:
		web.InternalError(w, "record profile", err)
	}
}

func (h *handler) dropObject(ctx context.Context, user, name string) {
	if err := h.store.Delete(ctx, objectKey(user, name)); err != nil {
		slog.Warn("drop profile object", "err", err)
	}
}

// unqueue takes a key off the sweeper's list before it is written again, so a delete queued
// earlier cannot remove the new file.
func (h *handler) unqueue(ctx context.Context, user, name string) error {
	_, err := h.pool.Exec(ctx, `delete from profile_trash where user_id = $1 and name_hmac = $2`, user, name)
	return err
}

// atLimit: the user already holds 10 other files, so a new name would be refused at the end.
func (h *handler) atLimit(ctx context.Context, user, name string) (bool, error) {
	var full bool
	err := h.pool.QueryRow(ctx, `select count(*) >= 10 and not bool_or(name_hmac = $2)
		from profile_files where user_id = $1`, user, name).Scan(&full)
	return full, err
}

// startUpload begins a multipart upload: POST /api/v1/profiles/{name}/uploads.
func (h *handler) startUpload(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	full, err := h.atLimit(r.Context(), user, name)
	if err == nil {
		err = h.unqueue(r.Context(), user, name)
	}
	if err != nil {
		web.InternalError(w, "start upload", err)
		return
	}
	if full {
		web.Error(w, http.StatusUnprocessableEntity, "profile_limit")
		return
	}
	id, err := h.store.CreateUpload(r.Context(), objectKey(user, name))
	if err != nil {
		web.InternalError(w, "start upload", err)
		return
	}
	web.JSON(w, http.StatusOK, map[string]any{
		"uploadId": id, "partSize": partSize, "maxParts": maxParts, "maxBytes": maxProfileBytes,
	})
}

func pathUpload(w http.ResponseWriter, r *http.Request) string {
	id := r.PathValue("upload")
	if !uploadID.MatchString(id) {
		web.Error(w, http.StatusBadRequest, "invalid_upload")
		return ""
	}
	return id
}

// partURL signs one part: POST /api/v1/profiles/{name}/uploads/{upload}/parts/{part} with
// {"size": n}. The URL accepts exactly n bytes.
func (h *handler) partURL(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	id := pathUpload(w, r)
	if id == "" {
		return
	}
	part, err := strconv.Atoi(r.PathValue("part"))
	if err != nil || part < 1 || part > maxParts {
		web.Error(w, http.StatusBadRequest, "invalid_part")
		return
	}
	var body struct {
		Size int64 `json:"size"`
	}
	if json.NewDecoder(io.LimitReader(r.Body, 1<<10)).Decode(&body) != nil || body.Size < 1 || body.Size > partSize {
		web.Error(w, http.StatusBadRequest, "invalid_size")
		return
	}
	url, expires := h.store.PartURL(objectKey(user, name), id, part, body.Size)
	web.JSON(w, http.StatusOK, map[string]any{"url": url, "expiresAt": expires.UTC()})
}

// completeUpload joins the parts: POST /api/v1/profiles/{name}/uploads/{upload}/complete with
// {"parts": [{"number", "etag"}]}. The finished file's size is checked before it is recorded.
func (h *handler) completeUpload(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	id := pathUpload(w, r)
	if id == "" {
		return
	}
	var body struct {
		Parts []objstore.Part `json:"parts"`
	}
	if json.NewDecoder(io.LimitReader(r.Body, 64<<10)).Decode(&body) != nil || len(body.Parts) == 0 || len(body.Parts) > maxParts {
		web.Error(w, http.StatusBadRequest, "invalid_parts")
		return
	}
	sort.Slice(body.Parts, func(i, j int) bool { return body.Parts[i].Number < body.Parts[j].Number })
	for i, p := range body.Parts {
		if p.Number != i+1 || p.ETag == "" || len(p.ETag) > 128 {
			web.Error(w, http.StatusBadRequest, "invalid_parts")
			return
		}
	}
	key := objectKey(user, name)
	switch err := h.store.CompleteUpload(r.Context(), key, id, body.Parts); {
	case errors.Is(err, objstore.ErrNotFound):
		web.Error(w, http.StatusNotFound, "not_found")
		return
	case err != nil:
		web.InternalError(w, "complete upload", err)
		return
	}
	size, err := h.store.Size(r.Context(), key)
	if err != nil {
		web.InternalError(w, "complete upload", err)
		return
	}
	if size > maxProfileBytes {
		h.dropObject(r.Context(), user, name)
		_, _ = h.pool.Exec(r.Context(), `delete from profile_files where user_id = $1 and name_hmac = $2`, user, name)
		web.Error(w, http.StatusRequestEntityTooLarge, "file_too_large")
		return
	}
	h.record(w, r, user, name, size)
}

// abortUpload drops an upload's parts: DELETE /api/v1/profiles/{name}/uploads/{upload}.
func (h *handler) abortUpload(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	id := pathUpload(w, r)
	if id == "" {
		return
	}
	if err := h.store.AbortUpload(r.Context(), objectKey(user, name), id); err != nil {
		web.InternalError(w, "abort upload", err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

// downloadURL: GET /api/v1/profiles/{name}/url, a presigned URL for the file.
func (h *handler) downloadURL(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	var size int64
	err := h.pool.QueryRow(r.Context(), `select bytes from profile_files
		where user_id = $1 and name_hmac = $2`, user, name).Scan(&size)
	switch {
	case errors.Is(err, pgx.ErrNoRows):
		web.Error(w, http.StatusNotFound, "not_found")
		return
	case err != nil:
		web.InternalError(w, "profile url", err)
		return
	}
	url, expires := h.store.GetURL(objectKey(user, name))
	web.JSON(w, http.StatusOK, map[string]any{"url": url, "bytes": size, "expiresAt": expires.UTC()})
}

// putProfile is the single-request upload of clients before 0.5.3, up to 10 MB: the API
// stores the body itself.
func (h *handler) putProfile(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, legacyMaxBytes))
	if err != nil {
		if tooLarge(err) {
			web.Error(w, http.StatusRequestEntityTooLarge, "file_too_large")
		} else {
			web.Error(w, http.StatusBadRequest, "invalid_body")
		}
		return
	}
	full, err := h.atLimit(r.Context(), user, name)
	if err == nil {
		err = h.unqueue(r.Context(), user, name)
	}
	if err != nil {
		web.InternalError(w, "put profile", err)
		return
	}
	if full {
		web.Error(w, http.StatusUnprocessableEntity, "profile_limit")
		return
	}
	if err := h.store.Put(r.Context(), objectKey(user, name), body); err != nil {
		web.InternalError(w, "put profile", err)
		return
	}
	h.record(w, r, user, name, int64(len(body)))
}

// getProfile streams the file, for clients before 0.5.3.
func (h *handler) getProfile(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	var size int64
	err := h.pool.QueryRow(r.Context(), `select bytes from profile_files
		where user_id = $1 and name_hmac = $2`, user, name).Scan(&size)
	if errors.Is(err, pgx.ErrNoRows) {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	} else if err != nil {
		web.InternalError(w, "get profile", err)
		return
	}
	body, err := h.store.Get(r.Context(), objectKey(user, name))
	if errors.Is(err, objstore.ErrNotFound) {
		web.Error(w, http.StatusNotFound, "not_found")
		return
	} else if err != nil {
		web.InternalError(w, "get profile", err)
		return
	}
	defer body.Close()
	w.Header().Set("Content-Type", "application/octet-stream")
	w.Header().Set("Content-Length", strconv.FormatInt(size, 10))
	_, _ = io.Copy(w, body)
}

// deleteProfile is idempotent, like deleteRow. The object goes with the sweeper.
func (h *handler) deleteProfile(w http.ResponseWriter, r *http.Request, user string) {
	name := profileFile(w, r)
	if name == "" {
		return
	}
	h.exec(w, r, "delete profile",
		`delete from profile_files where user_id = $1 and name_hmac = $2`, user, name)
}

// Sweep removes from the store the objects whose profile_files row is gone (profile_trash, filled
// by a trigger), until ctx ends. Each entry is held locked while its object is deleted.
func Sweep(ctx context.Context, pool *pgxpool.Pool, store objstore.Store, every time.Duration) {
	t := time.NewTicker(every)
	defer t.Stop()
	for {
		for sweepOne(ctx, pool, store) {
		}
		select {
		case <-ctx.Done():
			return
		case <-t.C:
		}
	}
}

// sweepOne deletes one queued object; false when the queue is empty or a step failed.
func sweepOne(ctx context.Context, pool *pgxpool.Pool, store objstore.Store) bool {
	tx, err := pool.Begin(ctx)
	if err != nil {
		return false
	}
	defer func() { _ = tx.Rollback(ctx) }()
	var user, name string
	err = tx.QueryRow(ctx, `select user_id, name_hmac from profile_trash
		order by queued_at limit 1 for update skip locked`).Scan(&user, &name)
	if err != nil {
		if !errors.Is(err, pgx.ErrNoRows) {
			slog.Warn("profile sweep", "err", err)
		}
		return false
	}
	var live bool
	if err := tx.QueryRow(ctx, `select exists (select 1 from profile_files
		where user_id = $1 and name_hmac = $2)`, user, name).Scan(&live); err != nil {
		return false
	}
	if !live {
		if err := store.Delete(ctx, objectKey(user, name)); err != nil {
			slog.Warn("profile sweep", "err", err)
			return false
		}
	}
	if _, err := tx.Exec(ctx, `delete from profile_trash where user_id = $1 and name_hmac = $2`, user, name); err != nil {
		return false
	}
	return tx.Commit(ctx) == nil
}
