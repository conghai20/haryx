//! GitHub Copilot CLI (`copilot`): the `copilot-cli` keychain item, `$COPILOT_HOME/config.json` only without a keychain. Task 5.

use super::tool::Tool;
use crate::error::Result;
use crate::paths::PathEnv;
use crate::provider::Provider;

/// The Copilot adapter for this machine.
pub fn tool(_env: &PathEnv) -> Result<Box<dyn Tool>> {
    // wave1: build the Copilot adapter here (a struct implementing `Tool`; see `swap/mod.rs`).
    Err(super::not_built(Provider::Copilot))
}
