//! Grok Build (`grok`): `$GROK_HOME/auth.json` (default `~/.grok/auth.json`), locked by `auth.json.lock`. Task 4.

use super::tool::Tool;
use crate::error::Result;
use crate::paths::PathEnv;
use crate::provider::Provider;

/// The Grok adapter for this machine.
pub fn tool(_env: &PathEnv) -> Result<Box<dyn Tool>> {
    // wave1: build the Grok adapter here (a struct implementing `Tool`; see `swap/mod.rs`).
    Err(super::not_built(Provider::Grok))
}
