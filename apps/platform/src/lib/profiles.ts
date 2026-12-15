// Profiles on the web: `GET /api/v1/profiles` lists files by object key only; their names live in
// the encrypted `profiles` index row. A download is the file `haryx sync profile pull` would import,
// checked against the name it is stored under (Rust `profiles::pull`).
import { openProfile, openStream, profileObjectKey, type SyncKey } from "./rowcrypto";
import type { ProfileEntry } from "./synced";

/** One file of `GET /api/v1/profiles` (server `sync.Profile`). */
export interface ServerProfile {
  name: string;
  bytes: number;
  updatedAt: string;
}

export interface ProfileItem extends ProfileEntry {
  /** Bytes stored on the server (encrypted), or null when the index names a file that is missing. */
  storedBytes: number | null;
  updatedAt: string | null;
}

/** The file extension `haryx ai profile import` reads (Rust `profile::FILE_EXTENSION`). */
export const FILE_EXTENSION = "haryx-profile";

/**
 * The index entries whose object key is the one derived from their name (so the index cannot point
 * one name at another's file), with what the server stores. `unnamed`: files no entry names.
 */
export async function joinProfiles(
  key: SyncKey,
  index: readonly ProfileEntry[],
  server: readonly ServerProfile[],
): Promise<{ items: ProfileItem[]; unnamed: number }> {
  const stored = new Map(server.map((p) => [p.name, p]));
  const items: ProfileItem[] = [];
  for (const entry of index) {
    if ((await profileObjectKey(key, entry.name)) !== entry.objectKey) continue;
    const file = stored.get(entry.objectKey);
    items.push({ ...entry, storedBytes: file?.bytes ?? null, updatedAt: file?.updatedAt ?? null });
  }
  const named = new Set(items.map((i) => i.objectKey));
  return { items, unnamed: server.filter((p) => !named.has(p.name)).length };
}

/** A download name for profile `name`: path separators and control characters replaced. */
export function fileName(name: string): string {
  const safe = name.replace(/[\u0000-\u001f\u007f/\\:*?"<>|]/g, "_").replace(/^\.+/, "_").trim() || "profile";
  return `${safe}.${FILE_EXTENSION}`;
}

export class ProfileError extends Error {}

/** The stored file opened as profile `name`, or a ProfileError saying why it cannot be. */
export async function openDownloaded(key: SyncKey, name: string, cipher: Uint8Array): Promise<Uint8Array> {
  const plain = await openProfile(key, name, cipher);
  if (!plain) throw new ProfileError(`The server's copy of “${name}” does not open with your sync key. Push it again from a machine.`);
  return plain;
}

/**
 * The stored file at `url` (a signed store URL), downloaded and opened as profile `name` while it
 * streams, as a Blob the browser can keep on disk. ProfileError when it is not that profile.
 */
export async function downloadProfile(key: SyncKey, name: string, url: string): Promise<Blob> {
  const res = await fetch(url);
  if (!res.ok || !res.body) throw new ProfileError(`The file store did not return “${name}” (${res.status}). Try again.`);
  const bad = () => new ProfileError(`The server's copy of “${name}” does not open with your sync key. Push it again from a machine.`);
  let plain: ReadableStream<Uint8Array>;
  try {
    plain = await openStream(key, res.body);
  } catch {
    throw bad();
  }
  const header = new TextEncoder().encode(`haryx-profile:${name}\n`);
  const reader = plain.getReader();
  const parts: Uint8Array[] = [];
  let checked = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      let chunk = value;
      if (checked < header.length) {
        const n = Math.min(header.length - checked, chunk.length);
        for (let i = 0; i < n; i++) if (chunk[i] !== header[checked + i]) throw bad();
        checked += n;
        chunk = chunk.subarray(n);
      }
      if (chunk.length) parts.push(chunk);
    }
  } catch (e) {
    throw e instanceof ProfileError ? e : bad();
  }
  if (checked < header.length) throw bad();
  return new Blob(parts as BlobPart[], { type: "application/octet-stream" });
}

/** A byte count for people: 812 B, 35 KB, 1.2 MB. */
export function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1).replace(/\.0$/, "")} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2).replace(/\.?0+$/, "")} GB`;
}
