// `haryx ai profile` argument lists for save and export, as macOS HaryXCore ProfileExportOptions /
// ProfileArgs build them. Defaults match the CLI's.

import { isFailure, parseCli } from "./account";
import type { RunResult } from "./types";

export interface ProfileParts {
  history: boolean;
  bundle: boolean;
  credentials: boolean;
  claudeJson: boolean;
  signed: boolean;
  cache: boolean;
  dirs: string[];
}

/** The shortest passphrase an encrypted export takes (macOS: "Passphrase (8+ characters)"). */
export const MIN_PASSPHRASE = 8;

function partArgs(p: ProfileParts): string[] {
  return [
    ...(p.history ? [] : ["--no-history"]),
    ...(p.credentials ? ["--credentials"] : []),
    ...(p.signed ? ["--signed"] : []),
    ...(p.claudeJson ? ["--claude-json"] : []),
    ...(p.cache ? ["--cache"] : []),
    ...p.dirs.flatMap((d) => ["--include-dir", d]),
  ];
}

export function saveArgs(name: string, p: ProfileParts, force: boolean): string[] {
  return ["ai", "profile", "save", name, ...partArgs(p), "--plugins", p.bundle ? "bundle" : "ref", ...(force ? ["--force"] : [])];
}

export function exportArgs(name: string, file: string, p: ProfileParts, encrypt: boolean): string[] {
  return [
    "ai", "profile", "export", name, file, ...partArgs(p),
    "--secrets", encrypt ? "encrypt" : "redact", "--plugins", p.bundle ? "bundle" : "ref",
  ];
}

/** Whether an export can go: credentials only travel encrypted, and an encrypted one needs a
 *  passphrase of 8+ characters typed the same twice. */
export function canExport(p: ProfileParts, encrypt: boolean, passphrase: string, again: string): boolean {
  if (p.credentials && !encrypt) return false;
  return !encrypt || (passphrase.length >= MIN_PASSPHRASE && passphrase === again);
}

/** A saved profile uploaded with `haryx sync profile push` (contract
 *  `packages/contracts/haryx/sync-profiles.json`). `bytes` is the export file's size; `pushedAt` Unix seconds. */
export interface ServerProfile {
  name: string;
  bytes: number;
  pushedAt: number;
}

/** The server's cap, as `haryx_core::sync::profiles::MAX_PROFILES` (macOS: ServerProfiles.limit). */
export const SERVER_LIMIT = 3;

/** `haryx sync profile …` argument lists, as macOS HaryXCore ServerProfiles builds them. */
export const serverArgs = {
  list: () => ["sync", "profile", "list", "--json"],
  push: (name: string) => ["sync", "profile", "push", name],
  pull: (name: string, force: boolean) => ["sync", "profile", "pull", name, ...(force ? ["--force"] : [])],
  remove: (name: string) => ["sync", "profile", "remove", name],
};

/** The server's profiles from `sync profile list --json`, by name, or the CLI's error words. */
export function parseServerList(r: RunResult): { profiles: ServerProfile[] } | { error: string } {
  const value = parseCli<{ profiles?: ServerProfile[] }>(r);
  if (isFailure(value)) return { error: value.message };
  if (!Array.isArray(value.profiles)) return { error: "Unexpected answer from haryx sync profile list." };
  return { profiles: [...value.profiles].sort((a, b) => a.name.localeCompare(b.name)) };
}

/** Why saved profile `name` cannot be uploaded now, or null. Re-uploading one already there
 *  replaces it, so only a new name is refused when the server is full. */
export function uploadBlocked(name: string, server: ServerProfile[]): string | null {
  if (server.length < SERVER_LIMIT || server.some((p) => p.name === name)) return null;
  return `The server keeps ${SERVER_LIMIT} profiles. Remove one under On the server to upload another.`;
}

/** The section's caption line: how full the server is. */
export function serverCountText(server: ServerProfile[]): string {
  return `${server.length} of ${SERVER_LIMIT} kept.${server.length >= SERVER_LIMIT ? " Full: remove one to upload another." : ""}`;
}
