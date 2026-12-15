//! Codex CLI accounts: ChatGPT sign-ins and OpenAI API keys (plan: `docs/codex-plan.md`).
//!
//! HaryX switches the one live Codex sign-in ([`live`]), so plain `codex`, the VS Code extension and
//! the Codex app all follow the active account.
//!
//! Layout under the store root, `providers/codex/`:
//! - `sequence.json`: the slots (number, alias, kind, email, plan, ids, `rev`; no secrets);
//! - each slot's sealed copy of its `auth.json`, through the same [`crate::credentials::CredentialStore`]
//!   as Claude's slot backups (Keychain service [`SECRET_SERVICE`] on macOS, sealed `.enc` files
//!   elsewhere, DPAPI on Windows);
//! - `switches.log`: `<unix seconds> <num>` per switch (history and repair);
//! - `usage.json`: the last limit readings, and `rollouts.json`: the rollout index.

pub mod auth;
pub mod autoswitch;
pub mod helper;
pub mod history;
pub mod keyring;
/// The shared refresh lease, kept at its old path for Codex's callers.
pub use super::lease;
pub mod limits;
pub mod live;
pub mod login;
pub mod refresh;
pub mod rollout;
pub mod running;
pub mod sessions;
pub mod store;
pub mod switch;

use serde::{Deserialize, Serialize};

pub use auth::{AuthJson, Identity};
pub use store::{Account, CodexStore, Settings, Synced};

/// Keychain service of the sealed slot copies (macOS).
pub const SECRET_SERVICE: &str = "haryx-codex";
/// How Codex CLI is installed when it is missing.
pub const INSTALL_HINT: &str = "npm install -g @openai/codex";

/// What an account signs in with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A ChatGPT plan sign-in (Plus, Pro, Business…), with OAuth tokens.
    #[serde(rename = "chatgpt")]
    ChatGpt,
    /// An OpenAI API key, billed per token.
    #[serde(rename = "api_key")]
    ApiKey,
}

impl Kind {
    /// The JSON name (`chatgpt`, `api_key`).
    pub fn name(self) -> &'static str {
        match self {
            Kind::ChatGpt => "chatgpt",
            Kind::ApiKey => "api_key",
        }
    }
}
