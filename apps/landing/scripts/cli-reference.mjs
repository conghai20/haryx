// Write the docs' CLI reference (src/data/cli-reference.json) from a haryx binary's own help:
//   node apps/landing/scripts/cli-reference.mjs cli/target/debug/haryx
// CI regenerates it and fails on a diff, so the reference never drifts from the CLI.
//
// Pages: `haryx --help`, `haryx ai --help`, then every command either one lists that has a help
// page of its own, and one level of subcommands under those. Commands that share their parent's
// help (most `haryx ai` account commands are flags of one parser) are documented on that page.
import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const bin = process.argv[2];
if (!bin) {
  console.error("usage: node cli-reference.mjs <path-to-haryx>");
  process.exit(2);
}
const out = fileURLToPath(new URL("../src/data/cli-reference.json", import.meta.url));

function help(args) {
  try {
    // A fixed width and no color, so the file is the same on every machine.
    return execFileSync(bin, [...args, "--help"], {
      encoding: "utf8",
      env: { ...process.env, COLUMNS: "100", NO_COLOR: "1", CLICOLOR: "0" },
      stdio: ["ignore", "pipe", "pipe"],
    }).trimEnd();
  } catch {
    return null; // no help page of its own
  }
}

// The commands a help page lists, with their one-line descriptions:
// "  haryx ai switch <num|email>   switch to …" → ["switch", "switch to …"] under prefix haryx ai;
// "  status   Show …" → ["status", "Show …"] under no prefix.
function listed(text, prefix) {
  const found = new Map();
  let section = "";
  for (const line of text.split("\n")) {
    if (/^\S.*:$/.test(line)) section = line;
    if (!/^(Commands|Actions):$/.test(section) || !/^\s/.test(line)) continue;
    const [head, desc = ""] = line.trim().split(/\s{2,}/);
    const words = head.split(/\s+/);
    if (words.slice(0, prefix.length).join(" ") !== prefix.join(" ")) continue;
    const name = words[prefix.length];
    if (name && /^[a-z][a-z-]*$/.test(name) && name !== "help" && !found.has(name)) found.set(name, desc);
  }
  return [...found];
}

// A page's own description: its first paragraph that is neither the usage line nor a section.
function description(text) {
  return text.split("\n\n").find((p) => !p.startsWith("Usage:") && !/^\S.*:\n/.test(`${p}\n`) && !/^\S.*:$/m.test(p.split("\n")[0]))?.replace(/\s*\n\s*/g, " ") ?? "";
}

const pages = [];
const seen = new Set();
function add(args, parentText, listedAs = "") {
  const text = help(args);
  if (!text || text === parentText || seen.has(text)) return null;
  seen.add(text);
  const about = description(text) || listedAs;
  pages.push({ command: ["haryx", ...args].join(" "), about, help: text });
  return text;
}

const top = add([], null);
const ai = add(["ai"], top);
const sections = [
  [[], top, ["haryx"]],
  [["ai"], ai, ["haryx", "ai"]],
];
for (const [path, text, prefix] of sections) {
  for (const [name, desc] of listed(text, prefix)) {
    if (path.length === 0 && name === "ai") continue;
    const sub = add([...path, name], text, desc);
    if (!sub) continue;
    // One level down. An action that is only a value of its parent's parser repeats the parent's
    // help or has none, and is skipped.
    for (const [child, childDesc] of listed(sub, [])) add([...path, name, child], sub, childDesc);
  }
}

// Other tools' accounts have a command set of their own behind `--provider`, which the listing
// above skips (it is a flag, not a command name).
for (const provider of ["gemini", "antigravity", "codex", "grok", "copilot", "zed"]) {
  const path = ["ai", "--provider", provider];
  const page = add(path, ai, `${provider} accounts`);
  if (page) for (const [child, desc] of listed(page, [])) add([...path, child], page, desc);
}

writeFileSync(out, `${JSON.stringify(pages, null, 2)}\n`);
console.log(`${pages.length} help pages → ${out}`);
