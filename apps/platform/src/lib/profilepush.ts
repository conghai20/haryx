// Uploading a profile from the browser, as `haryx sync profile push` does (Rust
// `sync::profiles::push`): the export file, behind a header naming it, is encrypted to the sync key
// in this tab as it is read, and goes up in parts straight to the object store with URLs the API
// signs. Then the encrypted `profiles` index row names it, written at the version it was read; a
// push another machine raced is tried again.
import { openDocument, profileObjectKey, sealRow, sealStream, type SyncKey, type SyncRow } from "./rowcrypto";
import { ApiError } from "./api";

/** Profiles one account may keep on the server (Rust `profiles::MAX_PROFILES`). */
export const MAX_PROFILES = 3;
/** Largest encrypted profile file; the API enforces the same (Rust `profiles::MAX_BYTES`). */
export const MAX_BYTES = 1024 * 1024 * 1024;
const MAX_NAME_LEN = 64;
const KIND = "profiles";
const utf8 = new TextEncoder();

export class PushError extends Error {}

/** The request function the console uses (`api` in auth.svelte.ts). */
export type Request = <T>(path: string, init?: RequestInit, as?: "json" | "bytes") => Promise<T>;
/** Sends one part to its signed URL and returns the store's ETag (fetch, in the app). */
export type SendPart = (url: string, body: Uint8Array) => Promise<string>;

/** Why `name` can't name a profile (Rust `profile::store::validate_name`), or null. */
export function nameProblem(name: string): string | null {
  if (!name) return "Give the profile a name.";
  if (name.length > MAX_NAME_LEN || name.startsWith(".") || !/^[A-Za-z0-9._-]+$/.test(name))
    return `Use up to ${MAX_NAME_LEN} letters, digits, '.', '_' or '-'.`;
  if (name === "default") return "'default' is the live ~/.claude and can't be uploaded.";
  return null;
}

/** A name suggested from a file name: `work.haryx-profile` → `work`. */
export const nameFromFile = (fileName: string) =>
  fileName.replace(/\.haryx-profile$/i, "").replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[.-]+/, "").slice(0, MAX_NAME_LEN);

/** An export file is a gzip'd tar (Rust `profile::archive`): check the gzip magic. */
export async function looksLikeProfile(file: Blob): Promise<boolean> {
  const head = new Uint8Array(await file.slice(0, 2).arrayBuffer());
  return head.length === 2 && head[0] === 0x1f && head[1] === 0x8b;
}

/** The file behind its `haryx-profile:<name>` header, as a stream. */
function framed(name: string, file: Blob): ReadableStream<Uint8Array> {
  const header = utf8.encode(`haryx-profile:${name}\n`);
  const body = file.stream().getReader();
  let sentHeader = false;
  return new ReadableStream<Uint8Array>({
    async pull(controller) {
      if (!sentHeader) {
        sentHeader = true;
        controller.enqueue(header);
        return;
      }
      const { done, value } = await body.read();
      if (done) controller.close();
      else controller.enqueue(value);
    },
    cancel: (reason) => body.cancel(reason),
  });
}

/** Cuts `stream` into parts of exactly `size` bytes (the last may be shorter). */
async function* chunks(stream: ReadableStream<Uint8Array>, size: number): AsyncGenerator<Uint8Array> {
  const reader = stream.getReader();
  let part = new Uint8Array(size);
  let filled = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    let at = 0;
    while (at < value.length) {
      const n = Math.min(size - filled, value.length - at);
      part.set(value.subarray(at, at + n), filled);
      filled += n;
      at += n;
      if (filled === size) {
        yield part;
        part = new Uint8Array(size);
        filled = 0;
      }
    }
  }
  if (filled > 0) yield part.subarray(0, filled);
}

interface Started {
  uploadId: string;
  partSize: number;
}

/** Encrypts and uploads the file as object `object`. Returns the encrypted size. */
async function upload(request: Request, send: SendPart, key: SyncKey, object: string, name: string, file: Blob, onProgress?: (sent: number) => void): Promise<number> {
  const base = `/profiles/${object}`;
  const start = await request<Started>(`${base}/uploads`, { method: "POST", body: "{}" });
  const parts: { number: number; etag: string }[] = [];
  let sent = 0;
  try {
    let number = 0;
    for await (const part of chunks(await sealStream(key, framed(name, file)), start.partSize)) {
      sent += part.length;
      if (sent > MAX_BYTES) throw new PushError(`This profile is over ${MAX_BYTES / (1024 * 1024 * 1024)} GB encrypted.`);
      number += 1;
      const { url } = await request<{ url: string }>(`${base}/uploads/${encodeURIComponent(start.uploadId)}/parts/${number}`, {
        method: "POST",
        body: JSON.stringify({ size: part.length }),
      });
      parts.push({ number, etag: await send(url, part) });
      onProgress?.(sent);
    }
    await request(`${base}/uploads/${encodeURIComponent(start.uploadId)}/complete`, { method: "POST", body: JSON.stringify({ parts }) });
    return sent;
  } catch (e) {
    await request(`${base}/uploads/${encodeURIComponent(start.uploadId)}`, { method: "DELETE" }).catch(() => {});
    throw e;
  }
}

export interface Pushed {
  name: string;
  bytes: number;
  pushedAt: number;
}

/** Uploads `file` as profile `name`, replacing one of that name. `now` is Unix seconds. */
export async function pushProfile(
  request: Request,
  send: SendPart,
  key: SyncKey,
  name: string,
  file: Blob,
  now: number,
  onProgress?: (sent: number) => void,
): Promise<Pushed> {
  const problem = nameProblem(name);
  if (problem) throw new PushError(problem);
  if (!(await looksLikeProfile(file))) throw new PushError("This isn't a HaryX profile file. Make one with 'haryx ai profile export'.");
  if (file.size > MAX_BYTES) throw new PushError(`This profile is over the ${MAX_BYTES / (1024 * 1024 * 1024)} GB limit.`);
  const object = await profileObjectKey(key, name);
  let uploaded = false;
  for (let attempt = 0; attempt < 3; attempt++) {
    const rows = await request<SyncRow[]>(`/sync/rows?kind=${KIND}`);
    const row = rows.find((r) => r.kind === KIND && r.key === "") ?? null;
    let values: Record<string, unknown> = {};
    if (row) {
      const opened = await openDocument(key, row);
      if (opened.status === "doc") values = { ...opened.doc.values };
    }
    if (!(object in values) && Object.keys(values).length >= MAX_PROFILES)
      throw new PushError(`At most ${MAX_PROFILES} profiles are kept on the server. Remove one from a Mac or PC first.`);
    if (!uploaded) {
      await upload(request, send, key, object, name, file, onProgress);
      uploaded = true;
    }
    const entry: Pushed = { name, bytes: file.size, pushedAt: now };
    values[object] = entry;
    const doc = { kind: KIND, key: "", version: row ? row.version + 1 : 1, values, changedAt: now };
    const body = await sealRow(key, utf8.encode(JSON.stringify(doc)));
    try {
      if (row) await request(`/sync/rows/${KIND}/`, { method: "PUT", body: JSON.stringify({ body }), headers: { "If-Match": String(row.version) } });
      else await request(`/sync/rows`, { method: "POST", body: JSON.stringify({ kind: KIND, key: "", body }) });
      return entry;
    } catch (e) {
      // Another machine moved the index first: read it again and retry (the file is already up).
      if (e instanceof ApiError && (e.kind === "conflict" || e.kind === "not_found")) continue;
      throw e;
    }
  }
  throw new PushError("Another machine kept changing your profile list. Try again.");
}

/** Sends a part with fetch; the store's ETag must be exposed to this origin (CORS). */
export const fetchPart: SendPart = async (url, body) => {
  const res = await fetch(url, { method: "PUT", body: body as BodyInit });
  if (!res.ok) throw new PushError(`The file store refused part of the upload (${res.status}). Try again.`);
  const etag = res.headers.get("ETag");
  if (!etag) throw new PushError("The file store did not confirm the upload. Try again.");
  return etag;
};
