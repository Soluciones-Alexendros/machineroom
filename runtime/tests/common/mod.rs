//! Helpers shared by the integration tests.

use std::process::Command;

/// `Command::env_clear` that keeps `LLVM_PROFILE_FILE`.
///
/// Under `cargo llvm-cov` the instrumented `mr` needs that variable to write its
/// profile where the report can find it. Without it the profile is written to
/// the working directory and lost, and the run shows as not covered. Outside a
/// coverage run the variable is unset and this is exactly `env_clear`.
pub trait ClearEnv {
    fn env_clear_keep_coverage(&mut self) -> &mut Command;
}

impl ClearEnv for Command {
    fn env_clear_keep_coverage(&mut self) -> &mut Command {
        self.env_clear();
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            self.env("LLVM_PROFILE_FILE", profile);
        }
        self
    }
}
