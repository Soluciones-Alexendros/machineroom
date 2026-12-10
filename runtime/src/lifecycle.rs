//! Transitional M2 lifecycle for `mr install/update/uninstall`.
//!
//! The runtime install itself is native (`release::install`). Harness linking
//! is delegated to the bundled Python installer while the native adapters land
//! in M11 (#170). Uninstall only removes resources recorded in a manifest, so a
//! user file or an unregistered directory is never deleted.

use crate::{Result, read_json, release};
use serde_json::{Map, Value, json};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const HARNESSES: [&str; 3] = ["grok-build", "codex", "opencode"];
pub const INSTALL_MANIFEST: &str = ".machineroom-install-manifest.json";
pub const FULL_MANIFEST: &str = ".machineroom-full-manifest.json";
const RUNTIME_MANIFEST: &str = ".runtime-manifest.json";
const ADAPTER: &str = "tools/harness/installer_cli.py";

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
    Err(format!("unsupported harness '{value}': use all|grok-build|codex|opencode").into())
}

fn home() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("HOME").ok_or("HOME is required")?,
    ))
}

fn harness_target(harness: &str, repo: &Path, user: bool) -> Result<PathBuf> {
    let (project, user_root) = match harness {
        "grok-build" => (".cursor", ".cursor"),
        "codex" => (".agents", ".agents"),
        "opencode" => (".opencode", "opencode"),
        _ => return Err(format!("unsupported harness '{harness}'").into()),
    };
    if !user {
        return Ok(std::path::absolute(repo)?.join(project));
    }
    if harness == "opencode" {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or(home()?.join(".config"));
        Ok(base.join(user_root))
    } else {
        Ok(home()?.join(user_root))
    }
}

fn push_scope(args: &mut Vec<OsString>, repo: &Path, user: bool) {
    if user {
        args.push("--user".into());
    } else {
        args.push("--repo".into());
        args.push(repo.as_os_str().to_owned());
    }
}

fn push_runtime(args: &mut Vec<OsString>, runtime: Option<&Path>) {
    if let Some(path) = runtime {
        args.push("--runtime".into());
        args.push(path.as_os_str().to_owned());
    }
}

fn python_available() -> bool {
    Command::new("python3")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Locate the transitional harness adapter: an explicit release source, the
/// `MR_SOURCE` checkout, the release payload around this binary, or the
/// installed runtime.
fn find_adapter(source: Option<&Path>, runtime: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = source {
        candidates.push(path.join(ADAPTER));
    }
    if let Some(value) = std::env::var_os("MR_SOURCE") {
        candidates.push(PathBuf::from(value).join(ADAPTER));
    }
    if let Ok(executable) = std::env::current_exe() {
        let mut cursor = executable.parent();
        for _ in 0..4 {
            let Some(directory) = cursor else { break };
            candidates.push(directory.join(ADAPTER));
            cursor = directory.parent();
        }
    }
    if let Some(path) = runtime {
        candidates.push(path.join(ADAPTER));
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn run_adapter(script: &Path, args: &[OsString]) -> Result<Value> {
    let output = Command::new("python3").arg(script).args(args).output()?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
        return Err(format!(
            "harness adapter {} exited {}: {}",
            args.first()
                .map(|arg| arg.to_string_lossy().into_owned())
                .unwrap_or_default(),
            output.status.code().unwrap_or(-1),
            if detail.is_empty() {
                "no stderr"
            } else {
                detail
            }
        )
        .into());
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("harness adapter returned invalid JSON: {error}").into())
}

fn adapter_args(
    command: &str,
    harness: &str,
    repo: &Path,
    user: bool,
    runtime: Option<&Path>,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![command.into(), "--harness".into(), harness.into()];
    push_scope(&mut args, repo, user);
    push_runtime(&mut args, runtime);
    args.push("--json".into());
    args
}

pub fn install(request: &InstallRequest) -> Result<(Value, u8)> {
    let harness = request
        .harness
        .as_deref()
        .ok_or("install requires --harness")?;
    let harnesses = expand_harness(harness)?;
    if request.uninstall {
        return uninstall(&UninstallRequest {
            harness: request.harness.clone(),
            repo: request.repo.clone(),
            user: request.user,
            runtime: None,
            dry_run: request.release.dry_run,
        });
    }
    let runtime = release::install(&request.release)?;
    if request.release.dry_run {
        return Ok((
            json!({
                "status": "simulated", "command": "install", "runtime": runtime,
                "harnesses": harnesses, "components": request.components,
                "detail": "dry-run: runtime and harness links were not written"
            }),
            0,
        ));
    }
    let script = find_adapter(
        request.release.source.as_deref(),
        request.release.runtime.as_deref(),
    )
    .filter(|_| python_available());
    let Some(script) = script else {
        return Ok((
            json!({
                "status": "not_run", "command": "install", "runtime": runtime,
                "harnesses": harnesses, "components": request.components,
                "reason": "python3 plus tools/harness/installer_cli.py is unavailable; \
                           the runtime is installed and harness linking becomes native in M11 (#170)"
            }),
            3,
        ));
    };
    let repo = request.repo.clone().unwrap_or(std::env::current_dir()?);
    let mut linked = Map::new();
    for harness in &harnesses {
        let target = harness_target(harness, &repo, request.user)?;
        let manifest = manifest_path(harness, &target);
        let previous = fs::read(&manifest).ok();
        let args = adapter_args(
            "harness-install",
            harness,
            &repo,
            request.user,
            request.release.runtime.as_deref(),
        );
        match run_adapter(&script, &args) {
            Ok(report) => {
                linked.insert(harness.clone(), report);
            }
            Err(error) => {
                let rollback = match rollback_harness(
                    &script,
                    harness,
                    &repo,
                    request.user,
                    request.release.runtime.as_deref(),
                    &manifest,
                    previous,
                ) {
                    Ok(value) => value.to_owned(),
                    Err(error) => format!("failed: {error}"),
                };
                return Ok((
                    json!({
                        "status": "failed", "command": "install", "runtime": runtime,
                        "harnesses": linked,
                        "failure": {"harness": harness, "detail": error.to_string(), "rollback": rollback}
                    }),
                    1,
                ));
            }
        }
    }
    let mut report = json!({
        "status": "ok", "command": "install", "runtime": runtime,
        "harnesses": linked, "components": request.components
    });
    if request.verify {
        let selection = if harnesses.len() == 3 {
            "all".to_owned()
        } else {
            harnesses[0].clone()
        };
        let args = adapter_args(
            "verify",
            &selection,
            &repo,
            request.user,
            request.release.runtime.as_deref(),
        );
        match run_adapter(&script, &args) {
            Ok(verification) => {
                let passed = verification["outcome"] == "pass";
                report["verify"] = verification;
                if !passed {
                    report["status"] = json!("failed");
                    return Ok((report, 1));
                }
            }
            Err(error) => {
                report["status"] = json!("failed");
                report["verify"] = json!({"outcome": "failed", "detail": error.to_string()});
                return Ok((report, 1));
            }
        }
    }
    Ok((report, 0))
}

/// Roll back a failed harness link only when this invocation changed the
/// manifest, so a previously healthy install is never removed by mistake.
fn rollback_harness(
    script: &Path,
    harness: &str,
    repo: &Path,
    user: bool,
    runtime: Option<&Path>,
    manifest: &Path,
    previous: Option<Vec<u8>>,
) -> Result<&'static str> {
    if fs::read(manifest).ok() == previous {
        return Ok("none");
    }
    let args = adapter_args("harness-uninstall", harness, repo, user, runtime);
    match run_adapter(script, &args) {
        Ok(_) => Ok("uninstalled"),
        Err(error) => Err(format!("harness rollback failed: {error}").into()),
    }
}

fn manifest_path(harness: &str, target: &Path) -> PathBuf {
    if harness == "grok-build" && target.join(FULL_MANIFEST).is_file() {
        target.join(FULL_MANIFEST)
    } else {
        target.join(INSTALL_MANIFEST)
    }
}

struct Scan {
    harness: String,
    user: bool,
    target: PathBuf,
    manifest: PathBuf,
    removals: Vec<PathBuf>,
    retained: Vec<PathBuf>,
}

fn owned_symlink(destination: &Path, source_root: &Path) -> bool {
    let Ok(metadata) = fs::symlink_metadata(destination) else {
        return false;
    };
    if !metadata.file_type().is_symlink() {
        return false;
    }
    fs::canonicalize(destination).is_ok_and(|resolved| resolved.starts_with(source_root))
}

fn source_root(manifest: &Value) -> Option<PathBuf> {
    let raw = PathBuf::from(manifest["source_root"].as_str()?);
    Some(raw.canonicalize().unwrap_or(raw))
}

fn scan_harness(harness: &str, repo: &Path, user: bool) -> Result<Option<Scan>> {
    let mut target = harness_target(harness, repo, user)?;
    if !target.join(INSTALL_MANIFEST).is_file()
        && !target.join(FULL_MANIFEST).is_file()
        && harness == "codex"
        && !user
    {
        let legacy = std::path::absolute(repo)?.join(".codex");
        if legacy.join(INSTALL_MANIFEST).is_file() {
            target = legacy;
        }
    }
    let full = target.join(FULL_MANIFEST);
    if full.is_file() {
        return scan_full(harness, user, target, full).map(Some);
    }
    let skills = target.join(INSTALL_MANIFEST);
    if !skills.is_file() {
        return Ok(None);
    }
    scan_skills(harness, user, target, skills).map(Some)
}

fn scan_skills(harness: &str, user: bool, target: PathBuf, manifest_path: PathBuf) -> Result<Scan> {
    let manifest = read_json(&manifest_path)?;
    let root = source_root(&manifest);
    let mut scan = Scan {
        harness: harness.to_owned(),
        user,
        target,
        manifest: manifest_path,
        removals: Vec::new(),
        retained: Vec::new(),
    };
    for item in manifest["resources"].as_array().into_iter().flatten() {
        let name = match item {
            Value::String(name) => name.as_str(),
            Value::Object(entry) => entry["path"].as_str().unwrap_or_default(),
            _ => continue,
        };
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            continue;
        }
        let destination = scan.target.join("skills").join(name);
        let owned = root
            .as_deref()
            .is_some_and(|root| owned_symlink(&destination, root));
        if owned {
            scan.removals.push(destination);
        } else if destination.exists() || destination.is_symlink() {
            scan.retained.push(destination);
        }
    }
    Ok(scan)
}

fn scan_full(harness: &str, user: bool, target: PathBuf, manifest_path: PathBuf) -> Result<Scan> {
    let manifest = read_json(&manifest_path)?;
    let root = source_root(&manifest);
    let mut scan = Scan {
        harness: harness.to_owned(),
        user,
        target,
        manifest: manifest_path,
        removals: Vec::new(),
        retained: Vec::new(),
    };
    for item in manifest["resources"].as_array().into_iter().flatten() {
        let (relative, kind) = match item {
            Value::String(path) => (path.as_str(), "symlink"),
            Value::Object(entry) => (
                entry["path"].as_str().unwrap_or_default(),
                entry["kind"].as_str().unwrap_or("symlink"),
            ),
            _ => continue,
        };
        if relative.is_empty() || relative.contains("..") {
            continue;
        }
        let destination = scan.target.join(relative);
        if !destination.exists() && !destination.is_symlink() {
            continue;
        }
        // Generated files (legacy user hooks.json) are never deleted: they may
        // carry operator edits, and config belongs to the user.
        if kind == "generated" {
            scan.retained.push(destination);
            continue;
        }
        let owned = root
            .as_deref()
            .is_some_and(|root| owned_symlink(&destination, root));
        if owned {
            scan.removals.push(destination);
        } else {
            scan.retained.push(destination);
        }
    }
    Ok(scan)
}

fn relative_names(scan: &Scan, paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| {
            path.strip_prefix(&scan.target)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

fn scan_report(scan: &Scan, dry_run: bool) -> Value {
    json!({
        "status": "ok", "harness": scan.harness,
        "scope": if scan.user { "user" } else { "project" },
        "target": scan.target, "manifest": scan.manifest,
        "removed": relative_names(scan, &scan.removals),
        "retained": relative_names(scan, &scan.retained),
        "dry_run": dry_run
    })
}

fn apply_scan(scan: &Scan) -> Result<Value> {
    for path in &scan.removals {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    match fs::remove_file(&scan.manifest) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(scan_report(scan, false))
}

fn apply_harness(
    scan: &Scan,
    script: Option<&Path>,
    repo: &Path,
    runtime: Option<&Path>,
) -> Result<Value> {
    if let Some(script) = script {
        let args = adapter_args("harness-uninstall", &scan.harness, repo, scan.user, runtime);
        return run_adapter(script, &args);
    }
    apply_scan(scan)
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
    let script = find_adapter(None, None).filter(|_| python_available());
    if let Some(selection) = request.harness.as_deref() {
        for harness in expand_harness(selection)? {
            let Some(scan) = scan_harness(&harness, &repo, request.user)? else {
                harnesses.insert(
                    harness.clone(),
                    json!({"status": "absent", "harness": harness,
                           "detail": "no harness manifest found; nothing is registered to remove"}),
                );
                continue;
            };
            if request.dry_run {
                harnesses.insert(harness, scan_report(&scan, true));
                continue;
            }
            match apply_harness(&scan, script.as_deref(), &repo, request.runtime.as_deref()) {
                Ok(report) => {
                    harnesses.insert(harness, report);
                }
                Err(error) => {
                    harnesses.insert(
                        harness,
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
