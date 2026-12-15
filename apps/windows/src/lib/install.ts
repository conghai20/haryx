// The tools HaryX's install window installs, by the names its title and messages use.

import type { InstallTool } from "./types";

/** The names the install window and its messages use (`install::Tool::name` in the backend). */
export const TOOL_NAMES: Record<InstallTool, string> = {
  claude: "Claude Code",
  gemini: "Gemini CLI",
  antigravity: "Antigravity CLI",
};

/** Whether `value` names a tool the install window installs. */
export function isInstallTool(value: unknown): value is InstallTool {
  return typeof value === "string" && Object.hasOwn(TOOL_NAMES, value);
}

/** The running line: "Installing Gemini CLI…". */
export function installingText(tool: InstallTool | import("./types").SkillTool): string {
  if (typeof tool === "object") return "Working on skills…";
  return `Installing ${TOOL_NAMES[tool]}…`;
}

export const adoptionPreview = (name: string, source: string) =>
  ["ai", "profile", "agents", "adopt", name, source, "--dry-run", "--json"];
