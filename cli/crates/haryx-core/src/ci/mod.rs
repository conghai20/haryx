//! CI secrets: put a token account (a setup-token or an API key) into a GitHub Actions secret, and
//! keep that secret on the account with the most quota left (plan: `docs/ci-secrets-plan.md`).
//!
//! A [`Target`] names one secret: a repository, an optional deployment environment and the secret
//! name. It either pins one account (by email) or follows the setup-token account with the most
//! headroom, read from the stored usage the rest of HaryX already keeps. [`sync`] pushes a target
//! only when its account or token changed since the last push, so running it every few minutes
//! costs one local read and no network call in the common case.
//!
//! HaryX never sees GitHub's API keys: the push runs `gh secret set` with the token on stdin, so it
//! uses the GitHub CLI's own sign-in and never puts the token on a command line.

mod pick;
mod store;
mod sync;
#[cfg(test)]
mod tests;

pub use pick::{Candidate, choose};
pub use store::{
    CiStore, LOCK_FILE, Pushed, STATE_FILE, Target, default_secret_for, normalize_environment,
    normalize_repo, normalize_secret_name,
};
pub use sync::{
    Action, Outcome, PushFn, TokenAccount, fingerprint, gh_delete, gh_push, plan_target, sync,
    token_accounts,
};

/// The secret claude-code-action reads a setup-token from.
pub const OAUTH_SECRET: &str = "CLAUDE_CODE_OAUTH_TOKEN";
/// The secret claude-code-action reads an API key from.
pub const API_KEY_SECRET: &str = "ANTHROPIC_API_KEY";
