// Which AI CLIs the site presents as shipped. Codex shipped in 0.3.13; while CODEX_RELEASED was
// false the site marked it as coming. The hero, features, roadmap, meta description and trust
// notes all read from here.
export const CODEX_RELEASED = true;

/** Grok Build, GitHub Copilot CLI and Zed: shipped in 0.5.0. */
export const SWAP_RELEASED = true;

/** "Claude, Gemini and Antigravity" today; Codex joins the list once released. */
export const PROVIDERS_IN_USE = SWAP_RELEASED
  ? "Claude, Gemini, Antigravity, Codex, Grok, GitHub Copilot, Zed and Kiro"
  : CODEX_RELEASED
    ? "Claude, Gemini, Antigravity and Codex"
    : "Claude, Gemini and Antigravity";

/** A short note to put after a provider list while Codex is unreleased; empty once it ships. */
export const CODEX_COMING = !CODEX_RELEASED
  ? "Codex is coming in the next release."
  : SWAP_RELEASED
    ? ""
    : "Grok, GitHub Copilot and Zed are coming in the next release.";

/** Kiro (wave 2): shipped in 0.6.0. */
export const KIRO_RELEASED = true;

/** Second brain workflows (`haryx brain workflow`): shipped in 0.6.0. */
export const WORKFLOWS_RELEASED = true;

/** CI secrets (`haryx ai ci`): shipped in 0.6.1. */
export const CI_SECRETS_RELEASED = true;

/** CI secrets for GitLab CI/CD variables (`haryx ai ci add --gitlab`): built, in the next release. */
export const CI_GITLAB_RELEASED = false;
