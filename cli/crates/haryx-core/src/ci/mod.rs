//! CI secrets: put a token account (a setup-token or an API key) into a GitHub Actions secret or a
//! GitLab CI/CD variable, and
//! keep that secret on the account with the most quota left (plan: `docs/ci-secrets-plan.md`).
//!
//! A [`Target`] names one secret: a repository, an optional deployment environment and the secret
//! name. It either pins one account (by email) or follows the setup-token account with the most
//! headroom, read from the stored usage the rest of HaryX already keeps. [`sync`] pushes a target
//! only when its account or token changed since the last push, so running it every few minutes
//! costs one local read and no network call in the common case.
//!
//! HaryX never holds a GitHub or GitLab credential: the push runs `gh secret set` or `glab variable
//! update|set` with the token on stdin, so it uses that CLI's own sign-in and never puts the token
//! on a command line.

mod forge;
mod pick;
mod store;
mod sync;
#[cfg(test)]
mod tests;

pub use forge::{Forge, delete, push};
pub use pick::{Candidate, choose};
pub use store::{CiStore, LOCK_FILE, Pushed, STATE_FILE, Target, default_secret_for};
pub use sync::{
    Action, Outcome, PushFn, TokenAccount, fingerprint, plan_target, sync, token_accounts,
};

/// The secret claude-code-action reads a setup-token from.
pub const OAUTH_SECRET: &str = "CLAUDE_CODE_OAUTH_TOKEN";
/// The secret claude-code-action reads an API key from.
pub const API_KEY_SECRET: &str = "ANTHROPIC_API_KEY";
