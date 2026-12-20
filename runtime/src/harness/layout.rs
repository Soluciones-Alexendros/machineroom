//! Native on-disk layout of every supported harness.
//!
//! These specs are the Rust counterpart of the retired
//! `tools/harness/installer.py::HARNESS_SPECS`. They only describe paths and
//! capabilities; materialization lives in [`super::install`] and verification
//! in [`super::verify`].
use crate::Result;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HarnessSpec {
    pub harness: &'static str,
    pub project_root: &'static str,
    pub user_root: &'static str,
    /// Resolve `user_root` under `${XDG_CONFIG_HOME:-$HOME/.config}`.
    pub xdg_config: bool,
    /// Grok Build installs the complete Cursor-compatible component set.
    pub full_components: bool,
    /// Harness binary used by native discovery (level B).
    pub binary: &'static str,
}

pub const HARNESSES: [&str; 4] = ["grok-build", "codex", "opencode", "claude-code"];

pub const GROK_BUILD: HarnessSpec = HarnessSpec {
    harness: "grok-build",
    project_root: ".cursor",
    user_root: ".cursor",
    xdg_config: false,
    full_components: true,
    binary: "grok",
};

pub const CODEX: HarnessSpec = HarnessSpec {
    harness: "codex",
    project_root: ".agents",
    user_root: ".agents",
    xdg_config: false,
    full_components: false,
    binary: "codex",
};

pub const OPENCODE: HarnessSpec = HarnessSpec {
    harness: "opencode",
    project_root: ".opencode",
    user_root: "opencode",
    xdg_config: true,
    full_components: false,
    binary: "opencode",
};

pub const CLAUDE_CODE: HarnessSpec = HarnessSpec {
    harness: "claude-code",
    project_root: ".claude",
    user_root: ".claude",
    xdg_config: false,
    full_components: true,
    binary: "claude",
};

pub const SPECS: [HarnessSpec; 4] = [GROK_BUILD, CODEX, OPENCODE, CLAUDE_CODE];

pub fn expand(value: &str) -> Result<Vec<&'static HarnessSpec>> {
    if value == "all" {
        return Ok(SPECS.iter().collect());
    }
    SPECS
        .iter()
        .find(|spec| spec.harness == value)
        .map(|spec| vec![spec])
        .ok_or_else(|| {
            format!("unsupported harness '{value}': use all|grok-build|codex|opencode|claude-code")
                .into()
        })
}

pub fn spec(harness: &str) -> Result<&'static HarnessSpec> {
    SPECS
        .iter()
        .find(|spec| spec.harness == harness)
        .ok_or_else(|| format!("unsupported harness '{harness}'").into())
}

pub fn home() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("HOME").ok_or("HOME is required")?,
    ))
}

pub fn project_target(harness: &str, repo: &Path) -> Result<PathBuf> {
    Ok(std::path::absolute(repo)?.join(spec(harness)?.project_root))
}

/// Resolve the user destination. OpenCode follows XDG; everything else is
/// relative to `$HOME`. An explicit `user_home` is a self-contained home: its
/// `.config` is used and the ambient `XDG_CONFIG_HOME` is ignored.
pub fn user_target(harness: &str, user_home: Option<&Path>) -> Result<PathBuf> {
    let spec = spec(harness)?;
    let base = match (spec.xdg_config, user_home) {
        (false, Some(home)) => home.to_owned(),
        (false, None) => home()?,
        (true, Some(home)) => home.join(".config"),
        (true, None) => std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or(home()?.join(".config")),
    };
    Ok(base.join(spec.user_root))
}

pub fn target(harness: &str, repo: &Path, user: bool, home: Option<&Path>) -> Result<PathBuf> {
    if user {
        user_target(harness, home)
    } else {
        project_target(harness, repo)
    }
}

/// Legacy Codex directory still installed by pre-M11 releases.
pub fn legacy_target(
    harness: &str,
    repo: &Path,
    user: bool,
    user_home: Option<&Path>,
) -> Result<Option<PathBuf>> {
    if harness != "codex" {
        return Ok(None);
    }
    if user {
        let home = match user_home {
            Some(home) => home.to_owned(),
            None => home()?,
        };
        return Ok(Some(home.join(".codex")));
    }
    Ok(Some(std::path::absolute(repo)?.join(".codex")))
}
