//! Zed: the `https://zed.dev` keychain item (macOS internet password, Windows target `zed:url=https://zed.dev`, Linux Secret Service). No network calls. Task 6.

use super::tool::Tool;
use crate::error::Result;
use crate::paths::PathEnv;
use crate::provider::Provider;

/// The Zed adapter for this machine.
pub fn tool(_env: &PathEnv) -> Result<Box<dyn Tool>> {
    // wave1: build the Zed adapter here (a struct implementing `Tool`; see `swap/mod.rs`).
    Err(super::not_built(Provider::Zed))
}
