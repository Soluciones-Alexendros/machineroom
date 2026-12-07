//! Dispatch a reviewed operator plan from the native CLI.
use crate::{Result, read_bounded, read_json, validate_release};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_PLAN_BYTES: u64 = 4 * 1024 * 1024;
pub(crate) const BUNDLE_STORE: &str = ".operator-releases";

pub(crate) fn has_operator(root: &Path) -> bool {
    root.join("machineroom").is_file() && root.join("tools/operator_cli.py").is_file()
}

fn verified_operator(root: &Path) -> Result<PathBuf> {
    validate_release(root)?;
    if !has_operator(root) {
        return Err("release does not include the plan executor".into());
    }
    Ok(root.join("machineroom"))
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn digest(path: &Path) -> io::Result<String> {
    let mut sha = Sha256::new();
    io::copy(&mut File::open(path)?, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}

fn bootstrap_bundle(runtime: &Path, executable: &Path, version: &Value) -> Result<Option<PathBuf>> {
    let Some(parent) = runtime.parent() else {
        return Ok(None);
    };
    let store = parent.join("releases");
    let entries = match fs::read_dir(store) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let executable = digest(executable)?;
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || !entry.file_name().to_str().is_some_and(is_digest) {
            continue;
        }
        let root = entry.path();
        let package = read_json(&root.join("package.json")).unwrap_or_default();
        if &package["version"] != version
            || digest(&root.join("bin/mr")).ok().as_deref() != Some(&executable)
        {
            continue;
        }
        return verified_operator(&root).map(Some);
    }
    Ok(None)
}

fn operator(executable: &Path, source: Option<&Path>) -> Result<PathBuf> {
    if let Some(source) = source {
        // An explicitly selected source can be a checkout during the coexistence period.
        let source = source.canonicalize()?;
        return if has_operator(&source) {
            Ok(source.join("machineroom"))
        } else {
            Err("MR_SOURCE does not contain the plan executor".into())
        };
    }
    let runtime = executable
        .parent()
        .and_then(Path::parent)
        .ok_or("cannot locate the installed plan executor")?;
    if has_operator(runtime) {
        return verified_operator(runtime);
    }
    let manifest = read_json(&runtime.join(".runtime-manifest.json")).unwrap_or_default();
    if let Some(value) = manifest["operator_bundle"].as_str() {
        if !is_digest(value) {
            return Err("invalid plan executor digest in runtime manifest".into());
        }
        let root = runtime
            .parent()
            .ok_or("missing runtime parent")?
            .join(BUNDLE_STORE)
            .join(value);
        if root.symlink_metadata()?.file_type().is_symlink()
            || digest(&root.join("machineroom.lock"))? != value
        {
            return Err("installed plan executor inventory has changed".into());
        }
        return verified_operator(&root);
    }
    if let Some(bundle) = bootstrap_bundle(runtime, executable, &manifest["version"])? {
        return Ok(bundle);
    }
    Err(
        "plan executor unavailable: use a verified release or set MR_SOURCE to the source tree"
            .into(),
    )
}

fn load_plan(path: &Path) -> Result<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    let bytes = read_bounded(file, MAX_PLAN_BYTES)?;
    let plan: Value = serde_json::from_slice(&bytes)?;
    if plan["version"] != 1
        || plan["repo"]
            .as_str()
            .is_none_or(|repo| !Path::new(repo).is_absolute())
        || plan["intention"].as_str().is_none()
        || plan["routine"].as_str().is_none()
        || plan["harness"].as_str().is_none()
    {
        return Err("expected a saved operator plan from machineroom plan".into());
    }
    Ok(bytes)
}

pub fn execute(path: &Path) -> Result<u8> {
    let plan = load_plan(path)?;
    let document: Value = serde_json::from_slice(&plan)?;
    let core = std::env::var("MR_CORE").ok();
    if core.as_deref() != Some("py") {
        match document["routine"].as_str() {
            Some("preparar") => return crate::native_plan::execute(&document),
            Some("auditar" | "diagnosticar") => {
                return crate::native_audit::execute(&document);
            }
            _ => {}
        }
    }
    let source = std::env::var_os("MR_SOURCE").map(PathBuf::from);
    let executable = std::env::current_exe()?;
    let operator = match operator(&executable, source.as_deref()) {
        Ok(operator) => operator,
        Err(error) => {
            eprintln!("blocked: {error}");
            return Ok(3);
        }
    };
    let mut command = Command::new(operator);
    if core.as_deref() == Some("py") {
        command.env_remove("MR_PLAN_CORE");
    } else {
        // The parent stays alive until the executor exits. This pins its binary across upgrades.
        command.env("MR_PLAN_CORE", format!("/proc/{}/exe", std::process::id()));
    }
    let mut child = command.args(["run", "-"]).stdin(Stdio::piped()).spawn()?;
    let written = child
        .stdin
        .take()
        .ok_or("missing executor stdin")?
        .write_all(&plan);
    let status = child.wait()?;
    if status.success() {
        written?;
    }
    Ok(status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(1))
}

pub fn generate(args: &[OsString]) -> Result<u8> {
    const USAGE: &str =
        "mr plan INTENTION [--out PLAN] [--harness grok-build|codex|opencode] [--repo DIR]";
    let mut args = args.iter();
    let Some(intention) = args.next().and_then(|value| value.to_str()) else {
        return Err(USAGE.into());
    };
    if matches!(intention, "--help" | "-h") {
        println!("{USAGE}");
        return Ok(0);
    }
    let mut repo = None;
    let mut out = None;
    let mut harness = None;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(USAGE)?;
        match flag.to_str() {
            Some("--repo") if repo.is_none() => repo = Some(PathBuf::from(value)),
            Some("--out") if out.is_none() => out = Some(PathBuf::from(value)),
            Some("--harness") if harness.is_none() => harness = Some(value.to_str().ok_or(USAGE)?),
            _ => return Err(USAGE.into()),
        }
    }
    let repo = repo.map_or_else(std::env::current_dir, Ok)?;
    match crate::router::routine(intention) {
        Some("repo_scan" | "self_audit") => {
            crate::native_audit::generate(intention, harness, &repo, out.as_deref())
        }
        _ => crate::native_plan::generate(intention, harness, &repo, out.as_deref()),
    }
}

pub fn exec_grok(args: &[OsString]) -> Result<u8> {
    let mut process = grok_command(args, &std::env::current_dir()?)?;
    // Keep the session leader's PID and streams so the supervisor can still cancel the full group.
    Err(process.exec().into())
}

pub(crate) fn grok_command(args: &[OsString], cwd: &Path) -> Result<Command> {
    let [binary, directory, permission, prompt, model @ ..] = args else {
        return Err("invalid Grok adapter request".into());
    };
    let binary = Path::new(binary);
    if !binary.is_absolute() || binary.file_name().and_then(|name| name.to_str()) != Some("grok") {
        return Err("Grok adapter requires the resolved grok executable".into());
    }
    let directory = Path::new(directory);
    if cwd.canonicalize()? != directory.canonicalize()? {
        return Err("Grok adapter working directory does not match the reviewed worktree".into());
    }
    if !matches!(permission.to_str(), Some("plan" | "acceptEdits")) || prompt.is_empty() {
        return Err("invalid Grok adapter permission or prompt".into());
    }
    let mut process = Command::new(binary);
    process.current_dir(cwd);
    process
        .args(["-p"])
        .arg(prompt)
        .args(["--cwd"])
        .arg(directory)
        .args(["--permission-mode"])
        .arg(permission);
    match model {
        [] => {}
        [model]
            if model
                .to_str()
                .is_some_and(|value| !value.is_empty() && !value.starts_with('-')) =>
        {
            process.arg("-m").arg(model);
        }
        _ => return Err("invalid Grok adapter model".into()),
    }
    process.args(["--sandbox", "enabled"]);
    Ok(process)
}
