// `haryx ai profile` argument lists for save and export, as macOS HaryXCore ProfileExportOptions /
// ProfileArgs build them. Defaults match the CLI's.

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
