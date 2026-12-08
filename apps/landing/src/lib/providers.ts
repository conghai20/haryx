// Which AI CLIs the site presents as shipped. Codex support is on main but not in a release
// yet (CHANGELOG.md, [Unreleased]), so the site marks it as coming. At the release that ships
// it, set CODEX_RELEASED to true: the hero, features, roadmap (its Codex and one-page-per-area rows
// move from Next to Shipped), meta description and trust notes all read from here.
export const CODEX_RELEASED = false;

/** "Claude, Gemini and Antigravity" today; Codex joins the list once released. */
export const PROVIDERS_IN_USE = CODEX_RELEASED
  ? "Claude, Gemini, Antigravity and Codex"
  : "Claude, Gemini and Antigravity";

/** A short note to put after a provider list while Codex is unreleased; empty once it ships. */
export const CODEX_COMING = CODEX_RELEASED ? "" : "Codex is coming in the next release.";
