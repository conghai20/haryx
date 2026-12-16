//! `haryx brain`: an Obsidian vault kept in a private GitHub repository, synced both ways on every
//! machine that runs HaryX (plan: `docs/second-brain-plan.md`). Git is the system `git` binary.

pub mod agents;
pub mod auth;
pub mod config;
pub mod connection;
pub mod git;
pub mod github;
pub mod obsidian;
pub mod scaffold;
pub mod schedule;
pub mod stage;
pub mod status;
pub mod sync;
pub mod workflow;

pub use config::{BrainConfig, BrainState, BrainStore, ErrorKind, SyncFailure};
pub use status::{BrainStatus, State};
pub use sync::Outcome;
