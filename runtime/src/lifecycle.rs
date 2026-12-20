//! Native `mr install/update/uninstall` lifecycle.
//!
//! The runtime install is native (`release::install`). Harness installation is
//! also native now: [`crate::harness`] materializes versioned skill packages and
//! records a manifest, so no `python3` or shell helper is invoked. Uninstall
//! only removes resources recorded in a manifest, so user files and
//! unregistered directories are never deleted.
use crate::harness;
use crate::{Result, release};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const HARNESSES: [&str; 4] = ["grok-build", "codex", "opencode", "claude-code"];
pub const INSTALL_MANIFEST: &str = harness::install::MANIFEST;
pub const FULL_MANIFEST: &str = harness::install::MANIFEST;
const RUNTIME_MANIFEST: &str = ".runtime-manifest.json";

#[derive(Default)]
pub struct InstallRequest {
    pub release: release::Options,
    pub harness: Option<String>,
    pub repo: Option<PathBuf>,
    pub user: bool,
    pub components: Option<String>,
    pub verify: bool,
    pub uninstall: bool,
}

pub struct UninstallRequest {
    pub harness: Option<String>,
    pub repo: Option<PathBuf>,
    pub user: bool,
    pub runtime: Option<PathBuf>,
    pub dry_run: bool,
}

pub fn expand_harness(value: &str) -> Result<Vec<String>> {
    if value == "all" {
        return Ok(HARNESSES.iter().map(|name| (*name).to_owned()).collect());
    }
    if HARNESSES.contains(&value) {
        return Ok(vec![value.to_owned()]);
    }
    Err(
        format!("unsupported harness '{value}': use all|grok-build|codex|opencode|claude-code")
            .into(),
    )
}

/// `mr install --harness all` materializes one skill catalog: `claude-code`
/// owns it and OpenCode (which also reads `.claude/skills`) only receives its
/// configuration. Grok Build's terminal UI reads the Claude Code tree natively.
/// `grok-build` (desktop `.cursor`) and `codex` stay available by name.
pub const SINGLE_INSTALL: [&str; 2] = ["claude-code", "opencode"];

fn install_harnesses(value: &str) -> Result<Vec<String>> {
    if value == "all" {
        return Ok(SINGLE_INSTALL
            .iter()
            .map(|name| (*name).to_owned())
            .collect());
    }
    expand_harness(value)
}

fn home() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("HOME").ok_or("HOME is required")?,
    ))
}

fn runtime_source(report: &Value) -> Result<PathBuf> {
    report["destination"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| "runtime install report has no destination".into())
}

fn reused_runtime(path: &Path, version: &str) -> Value {
    json!({
        "status": "ok", "version": version, "destination": path, "reused": true
    })
}

/// Install or reuse the runtime, then materialize every selected harness.
pub fn install(request: &InstallRequest) -> Result<(Value, u8)> {
    let harness = request
        .harness
        .as_deref()
        .ok_or("install requires --harness")?;
    let single = harness == "all";
    let harnesses = if request.uninstall {
        expand_harness(harness)?
    } else {
        install_harnesses(harness)?
    };
    if request.uninstall {
        return uninstall(&UninstallRequest {
            harness: request.harness.clone(),
            repo: request.repo.clone(),
            user: request.user,
            runtime: None,
            dry_run: request.release.dry_run,
        });
    }
    let explicit = request.release.version.is_some()
        || request.release.source.is_some()
        || request.release.latest;
    let installed = if explicit {
        None
    } else {
        release::installed(request.release.runtime.as_deref())?
    };
    let runtime = match &installed {
        Some((path, version)) => reused_runtime(path, &version.to_string()),
        None => release::install(&request.release)?,
    };
    if request.release.dry_run {
        return Ok((
            json!({
                "status": "simulated", "command": "install", "runtime": runtime,
                "harnesses": harnesses, "components": request.components,
                "detail": "dry-run: runtime and harness packages were not written"
            }),
            0,
        ));
    }
    let source = runtime_source(&runtime)?;
    let repo = request.repo.clone().unwrap_or(std::env::current_dir()?);
    let mut installed_harnesses = Map::new();
    for harness_name in &harnesses {
        let spec = harness::layout::spec(harness_name)?;
        let components = match request.components.as_deref() {
            _ if single && harness_name == "opencode" => harness::install::Components::Config,
            None if spec.full_components => harness::install::Components::Full,
            value => harness::install::Components::parse(value)?,
        };
        let target = harness::layout::target(harness_name, &repo, request.user, None)?;
        let manifest = target.join(harness::install::MANIFEST);
        let previous = fs::read(&manifest).ok();
        let result = harness::install::install(&harness::install::Request {
            harness: harness_name.clone(),
            source: source.clone(),
            repo: repo.clone(),
            user: request.user,
            home: None,
            components,
            dry_run: false,
        });
        match result {
            Ok(report) => {
                installed_harnesses.insert(harness_name.clone(), report);
            }
            Err(error) => {
                let rollback = if fs::read(&manifest).ok() != previous {
                    match harness::install::uninstall(
                        harness_name,
                        &repo,
                        request.user,
                        None,
                        false,
                    ) {
                        Ok(_) => "uninstalled",
                        Err(_) => "failed",
                    }
                } else {
                    "none"
                };
                return Ok((
                    json!({
                        "status": "failed", "command": "install", "runtime": runtime,
                        "harnesses": installed_harnesses,
                        "failure": {
                            "harness": harness_name, "detail": error.to_string(),
                            "rollback": rollback
                        }
                    }),
                    1,
                ));
            }
        }
    }
    let mut report = json!({
        "status": "ok", "command": "install", "runtime": runtime,
        "harnesses": installed_harnesses, "components": request.components
    });
    if request.verify {
        let mut outcome = "pass";
        let mut verification = Map::new();
        for harness_name in &harnesses {
            let target = harness::layout::target(harness_name, &repo, request.user, None)?;
            let verified = harness::verify::report(&source, &target, harness_name)?;
            if verified.outcome() != "pass" {
                outcome = "fail";
            }
            verification.insert(
                harness_name.clone(),
                json!({
                    "outcome": verified.outcome(),
                    "detail": verified.detail(harness_name),
                    "manifest": verified.manifest,
                }),
            );
        }
        report["verify"] = json!({"outcome": outcome, "harnesses": verification});
        if outcome != "pass" {
            report["status"] = json!("failed");
            return Ok((report, 1));
        }
    }
    Ok((report, 0))
}

fn runtime_paths(explicit: Option<&Path>) -> Result<(Option<PathBuf>, PathBuf)> {
    if let Some(path) = explicit {
        return Ok((None, std::path::absolute(path)?));
    }
    let home = home()?;
    let alias = home.join(".machineroom");
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    Ok((Some(alias), data.join("machineroom").join("current")))
}

fn active_runtime(alias: &Option<PathBuf>, current: &Path) -> Option<PathBuf> {
    if fs::symlink_metadata(current).is_ok_and(|metadata| metadata.is_dir())
        && current.join(RUNTIME_MANIFEST).is_file()
    {
        return Some(current.to_owned());
    }
    if let Some(alias) = alias
        && fs::symlink_metadata(alias).is_ok_and(|metadata| metadata.is_dir())
        && alias.join(RUNTIME_MANIFEST).is_file()
    {
        return Some(alias.clone());
    }
    None
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

fn uninstall_runtime(explicit: Option<&Path>, dry_run: bool) -> Result<Value> {
    let (alias, current) = runtime_paths(explicit)?;
    // A symlink is never traversed: only the link itself is removed.
    if is_symlink(&current) {
        if !dry_run {
            fs::remove_file(&current)?;
        }
        return Ok(json!({
            "status": "ok", "runtime": current, "removed": true,
            "alias": true, "dry_run": dry_run
        }));
    }
    if let Some(alias) = &alias
        && is_symlink(alias)
        && fs::metadata(alias).is_err()
    {
        if !dry_run {
            fs::remove_file(alias)?;
        }
        return Ok(json!({"status": "ok", "runtime": alias, "removed": true, "alias": true}));
    }
    let Some(root) = active_runtime(&alias, &current) else {
        return Ok(json!({
            "status": "absent", "runtime": current, "removed": false,
            "detail": "no runtime manifest found; nothing is registered to remove"
        }));
    };
    if explicit.is_some() && is_symlink(&root) {
        return Ok(json!({
            "status": "refused", "runtime": root, "removed": false,
            "detail": "runtime path is a symlink; refusing to traverse it"
        }));
    }
    let summary = json!({
        "status": if dry_run { "simulated" } else { "ok" },
        "runtime": root, "removed": true, "dry_run": dry_run
    });
    if dry_run {
        return Ok(summary);
    }
    if let Some(alias) = &alias
        && is_symlink(alias)
        && fs::canonicalize(alias).is_ok_and(|path| path == root)
    {
        fs::remove_file(alias)?;
    }
    if let Some(store) = root
        .file_name()
        .map(|name| root.with_file_name(format!(".activation-{}", name.to_string_lossy())))
        && fs::symlink_metadata(&store).is_ok_and(|metadata| metadata.is_dir())
    {
        fs::remove_dir_all(&store)?;
    }
    if fs::symlink_metadata(&root).is_ok_and(|metadata| metadata.is_dir()) {
        fs::remove_dir_all(&root)?;
    }
    Ok(summary)
}

pub fn uninstall(request: &UninstallRequest) -> Result<(Value, u8)> {
    let repo = request.repo.clone().unwrap_or(std::env::current_dir()?);
    let runtime_requested = request.harness.is_none() || request.runtime.is_some();
    let mut harnesses = Map::new();
    let mut code = 0u8;
    if let Some(selection) = request.harness.as_deref() {
        for harness_name in expand_harness(selection)? {
            match harness::install::uninstall(
                &harness_name,
                &repo,
                request.user,
                None,
                request.dry_run,
            ) {
                Ok(report) => {
                    harnesses.insert(harness_name, report);
                }
                Err(error) => {
                    harnesses.insert(
                        harness_name,
                        json!({"status": "failed", "detail": error.to_string()}),
                    );
                    code = 1;
                }
            }
        }
    }
    let runtime = if runtime_requested {
        Some(uninstall_runtime(
            request.runtime.as_deref(),
            request.dry_run,
        )?)
    } else {
        None
    };
    if let Some(report) = &runtime
        && report["status"] == "refused"
    {
        code = 1;
    }
    Ok((
        json!({
            "status": if code == 0 { "ok" } else { "failed" },
            "command": "uninstall", "dry_run": request.dry_run,
            "harnesses": harnesses, "runtime": runtime
        }),
        code,
    ))
}
