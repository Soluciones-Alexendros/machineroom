//! Native harness adapters (M11).
//!
//! `layout` describes where each client reads skills; `install` materializes
//! versioned packages and records a manifest; `verify` checks the manifest and
//! per-file digests. No shell or symlink into the checkout is required; grok-build
//! `--components full` runs hooks through the native `mr hook` binary
//! (`--protocol cursor` for grok-build, `--protocol claude` for claude-code).
pub mod install;
pub mod layout;
pub mod verify;
