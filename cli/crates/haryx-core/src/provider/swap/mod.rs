//! One seam for the tools whose single live sign-in HaryX swaps (plan:
//! `docs/new-providers-plan.md`, Design): Grok, GitHub Copilot CLI and Zed in wave 1; Cursor,
//! Windsurf and Kiro in wave 2.
//!
//! # README: how an adapter plugs in
//!
//! A tool differs from the others only in where its sign-in lives, who it belongs to, how it signs
//! in, and how its usage is read. Everything else (slots, sealing, capture back, the switch log,
//! `appRunning`, `--reopen`, add/cancel/restore, `list --json`) is shared here.
//!
//! 1. Write `swap/<id>.rs` (already stubbed for `grok`, `copilot`, `zed`): a struct that
//!    implements [`tool::Tool`], and `pub fn tool(env: &PathEnv) -> Result<Box<dyn Tool>>` that
//!    builds it from the environment (`GROK_HOME`, `COPILOT_HOME`, …).
//! 2. Compose a live store from [`live`] rather than touching files or keychains yourself:
//!    - [`live::file::LiveFile`]: `LiveFile::new(path).locked_by(lock_path)` (Grok:
//!      `auth.json` + `auth.json.lock`); writes are atomic at 0600 under the tool's own flock.
//!    - [`live::keychain::LiveKeychain`]: [`live::keychain::Item`] says which item per OS (macOS
//!      generic or internet password, Windows Credential Manager target, Linux Secret Service
//!      attributes). The stored text is a JSON envelope `{account, password}`, so the keychain
//!      account (Zed's user id, Copilot's `host:login`) travels with the token.
//!
//!    Forward `read_live`/`write_live`/`clear_live`/`forget_previous` to it. Every live store keeps
//!    the value it replaced (`.haryx-previous`) until [`switch::settle`] sees the tool running on
//!    the new one.
//! 3. `identity` reads who a sign-in belongs to from the sign-in alone (no network for Zed), with
//!    a stable `key` (user id), never a token. It must fail for text the tool cannot keep: the
//!    switch then backs that text up instead of losing it.
//! 4. `app()` for editor apps (Zed): a switch with the app open fails with `appRunning`
//!    (exit code 3) unless `--reopen`. `cli_processes()` names CLI sessions that keep their old
//!    account until restarted (a warning, not an error).
//! 5. `sign_in()`: [`tool::SignIn::Command`] runs in the terminal (`grok login`), or
//!    [`tool::SignIn::OpenApp`] opens the app and waits. Never a tool's sign-out command.
//! 6. Optional: `api_key` (Grok `add-key`), `usage`, `refresh` (Grok rotates refresh tokens:
//!    refresh under the tool's lock, and only while this machine holds [`crate::provider::lease`]).
//! 7. Register it in [`tool_for`] (already done for wave 1) and test it against the fakes in
//!    `fake.rs` and the in-memory live stores (`MemoryLive`, `MemoryKeychain`).
//!
//! Tokens never reach logs, errors or JSON: [`tool::Secret`] hides itself from `Debug`.

pub mod add;
pub mod app;
pub mod copilot;
pub mod grok;
pub mod listing;
pub mod live;
pub mod refresh;
pub mod store;
pub mod switch;
pub mod tool;
pub mod usage;
pub mod zed;

#[cfg(test)]
pub(crate) mod fake;

pub use store::{Account, Saved, SwapStore};
pub use tool::{AppInfo, Credential, Identity, Secret, SignIn, Tool, Usage, UsageWindow};

use crate::error::{Error, Result};
use crate::paths::PathEnv;
use crate::provider::Provider;

/// The adapter for a swap provider, `None` for the providers with their own modules (Claude,
/// Gemini, Antigravity, Codex).
pub fn tool_for(provider: Provider, env: &PathEnv) -> Option<Result<Box<dyn Tool>>> {
    match provider {
        Provider::Grok => Some(grok::tool(env)),
        Provider::Copilot => Some(copilot::tool(env)),
        Provider::Zed => Some(zed::tool(env)),
        Provider::Claude | Provider::Gemini | Provider::Antigravity | Provider::Codex => None,
    }
}

/// Whether a provider goes through this module.
pub fn is_swap(provider: Provider) -> bool {
    matches!(provider, Provider::Grok | Provider::Copilot | Provider::Zed)
}

/// The error of an adapter that is not written yet.
pub(crate) fn not_built(provider: Provider) -> Error {
    Error::Validation(format!(
        "{} accounts are not available in this build yet",
        provider.label()
    ))
}
