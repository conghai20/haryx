import { describe, expect, it } from "vitest";
import fixture from "./fixtures/sync-fixture.json";
import { ApiError } from "./api";
import { importSyncKey, openDocument, openProfile, profileObjectKey, type SyncRow } from "./rowcrypto";
import { MAX_PROFILES, nameFromFile, nameProblem, pushProfile, PushError, type Request, type SendPart } from "./profilepush";
import { parseProfileIndex } from "./synced";

const NOW = 1_800_000_000;
/** The fake API's part size: small, so a file spans several parts. */
const PART = 64;
const gzBytes = (n = 32) => Uint8Array.from({ length: n }, (_, i) => (i === 0 ? 0x1f : i === 1 ? 0x8b : i % 251));
const gz = (n = 32) => new Blob([gzBytes(n) as BlobPart]);

interface Upload {
  object: string;
  parts: Map<number, Uint8Array>;
}

/** A fake API with the server's semantics (rows: insert conflicts, If-Match updates; profiles:
 * multipart uploads), and a fake store the parts are sent to. */
function server(opts: { raceOnce?: boolean } = {}) {
  const rows: SyncRow[] = [];
  const files = new Map<string, Uint8Array>();
  const uploads = new Map<string, Upload>();
  let raced = false;
  let next = 0;

  const send: SendPart = async (url, body) => {
    const [id, n, size] = url.slice("store://".length).split("/");
    expect(body.length).toBe(Number(size));
    uploads.get(id!)!.parts.set(Number(n), body.slice());
    return `"e${n}"`;
  };

  const uploadRoute = (method: string, path: string, init: RequestInit) => {
    const m = /^\/profiles\/([0-9a-f]+)\/uploads(?:\/([^/]+)(?:\/(?:parts\/(\d+)|(complete)))?)?$/.exec(path);
    if (!m) return null;
    const [, object, id, part, complete] = m;
    if (!id) {
      next += 1;
      uploads.set(`u${next}`, { object: object!, parts: new Map() });
      return { uploadId: `u${next}`, partSize: PART };
    }
    const u = uploads.get(id)!;
    if (method === "DELETE") {
      uploads.delete(id);
      return {};
    }
    if (part) {
      const size = (JSON.parse(init.body as string) as { size: number }).size;
      expect(size).toBeGreaterThan(0);
      expect(size).toBeLessThanOrEqual(PART);
      return { url: `store://${id}/${part}/${size}` };
    }
    if (complete) {
      const parts = (JSON.parse(init.body as string) as { parts: { number: number; etag: string }[] }).parts;
      parts.forEach((p, i) => expect(p).toEqual({ number: i + 1, etag: `"e${i + 1}"` }));
      files.set(u.object, Uint8Array.from(parts.flatMap((p) => [...u.parts.get(p.number)!])));
      uploads.delete(id);
      return {};
    }
    return null;
  };

  const request = (async (path: string, init: RequestInit = {}) => {
    const method = init.method ?? "GET";
    if (method === "GET" && path.startsWith("/sync/rows")) return rows.map((r) => ({ ...r }));
    const up = uploadRoute(method, path, init);
    if (up) return up;
    const body = JSON.parse(init.body as string) as { body: string; kind?: string; key?: string };
    if (method === "POST") {
      if (rows.some((r) => r.kind === body.kind && r.key === body.key)) throw new ApiError("conflict", 409);
      rows.push({ kind: body.kind!, key: body.key!, body: body.body, version: 1, updatedAt: "" });
      return rows.at(-1);
    }
    const row = rows.find((r) => r.kind === "profiles" && r.key === "")!;
    if (opts.raceOnce && !raced) {
      raced = true;
      throw new ApiError("conflict", 412); // another machine got there first; reading again sees the same row
    }
    if (String(row.version) !== new Headers(init.headers).get("If-Match")) throw new ApiError("conflict", 412);
    row.body = body.body;
    row.version += 1;
    return row;
  }) as Request;

  return { request, send, rows, files, uploads };
}

describe("pushProfile", () => {
  it("uploads the file framed and sealed in parts, and names it in the index, readable as the CLI reads it", async () => {
    const key = await importSyncKey(fixture.secret);
    const s = server();
    const file = gzBytes(300);
    const sent: number[] = [];
    await pushProfile(s.request, s.send, key, "work", new Blob([file as BlobPart]), NOW, (n) => sent.push(n));
    const object = await profileObjectKey(key, "work");
    expect(await openProfile(key, "work", s.files.get(object)!)).toEqual(file);
    expect(sent.length).toBeGreaterThan(4); // several parts
    expect(s.uploads.size).toBe(0);
    const opened = await openDocument(key, s.rows[0]!);
    expect(opened.status).toBe("doc");
    if (opened.status !== "doc") return;
    expect(parseProfileIndex(opened.doc.values)).toEqual([{ objectKey: object, name: "work", bytes: 300, pushedAt: NOW }]);
  });

  it("updates the index at its version, retrying when another machine moved it, without uploading again", async () => {
    const key = await importSyncKey(fixture.secret);
    const s = server({ raceOnce: true });
    await pushProfile(s.request, s.send, key, "a", gz(), NOW);
    await pushProfile(s.request, s.send, key, "b", gz(), NOW + 1);
    const opened = await openDocument(key, s.rows[0]!);
    expect(opened.status === "doc" && Object.keys(opened.doc.values)).toHaveLength(2);
  });

  it("refuses a fourth profile but replaces one of the same name", async () => {
    const key = await importSyncKey(fixture.secret);
    const s = server();
    for (const n of ["a", "b", "c"]) await pushProfile(s.request, s.send, key, n, gz(), NOW);
    await expect(pushProfile(s.request, s.send, key, "d", gz(), NOW)).rejects.toBeInstanceOf(PushError);
    await expect(pushProfile(s.request, s.send, key, "a", gz(40), NOW)).resolves.toMatchObject({ bytes: 40 });
    expect(MAX_PROFILES).toBe(3);
  });

  it("aborts the upload when a part fails", async () => {
    const key = await importSyncKey(fixture.secret);
    const s = server();
    const failing: SendPart = async () => {
      throw new PushError("store down");
    };
    await expect(pushProfile(s.request, failing, key, "a", gz(200), NOW)).rejects.toThrow("store down");
    expect(s.uploads.size).toBe(0);
    expect(s.rows).toHaveLength(0);
  });

  it("refuses a file that is not a profile export", async () => {
    const key = await importSyncKey(fixture.secret);
    const s = server();
    await expect(pushProfile(s.request, s.send, key, "a", new Blob([new Uint8Array([1, 2, 3])]), NOW)).rejects.toThrow(/isn't a HaryX profile/);
  });
});

describe("names", () => {
  it("follows the CLI's rules", () => {
    expect(nameProblem("work-2.mac")).toBeNull();
    expect(nameProblem("")).not.toBeNull();
    expect(nameProblem(".hidden")).not.toBeNull();
    expect(nameProblem("has space")).not.toBeNull();
    expect(nameProblem("default")).not.toBeNull();
    expect(nameProblem("x".repeat(65))).not.toBeNull();
  });
  it("suggests one from the file name", () => {
    expect(nameFromFile("work.haryx-profile")).toBe("work");
    expect(nameFromFile("My Setup (1).haryx-profile")).toBe("My-Setup-1-");
  });
});
