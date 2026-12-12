//! Native harness adapters (M11).
//!
//! `layout` describes where each client reads skills; `install` materializes
//! versioned packages and records a manifest; `verify` checks the manifest and
//! per-file digests. No shell or symlink into the checkout is required; Python is
//! only needed at run time by the grok-build hooks of `--components full`.
pub mod install;
pub mod layout;
pub mod verify;
