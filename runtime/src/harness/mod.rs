//! Native harness adapters (M11).
//!
//! `layout` describes where each client reads skills; `install` materializes
//! versioned packages and records a manifest; `verify` checks the manifest and
//! per-file digests. No Python, shell or symlink into the checkout is required.
pub mod install;
pub mod layout;
pub mod verify;
