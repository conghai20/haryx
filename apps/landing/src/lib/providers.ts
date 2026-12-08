// Which AI CLIs the site presents as shipped. Codex shipped in 0.3.13; while CODEX_RELEASED was
// false the site marked it as coming. The hero, features, roadmap, meta description and trust
// notes all read from here.
export const CODEX_RELEASED = true;

/** "Claude, Gemini and Antigravity" today; Codex joins the list once released. */
export const PROVIDERS_IN_USE = CODEX_RELEASED
  ? "Claude, Gemini, Antigravity and Codex"
  : "Claude, Gemini and Antigravity";

/** A short note to put after a provider list while Codex is unreleased; empty once it ships. */
export const CODEX_COMING = CODEX_RELEASED ? "" : "Codex is coming in the next release.";
