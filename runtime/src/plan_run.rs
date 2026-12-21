//! Dispatch a reviewed operator plan from the native CLI.
use crate::{Result, read_bounded};
use serde_json::Value;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_PLAN_BYTES: u64 = 4 * 1024 * 1024;
pub(crate) const BUNDLE_STORE: &str = ".operator-releases";

/// Legacy payloads (≤11.2) shipped `tools/operator_cli.py`. The native runtime
/// no longer produces it, so current payloads skip the bundle cache while old
/// ones can still cache their executor.
pub(crate) fn has_operator(root: &Path) -> bool {
    root.join("machineroom").is_file() && root.join("tools/operator_cli.py").is_file()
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
    // The reviewed `preparar` plan keeps its reconstruction check; `auditar` and
    // `diagnosticar` run natively (restored after the #138 rebase orphaned
    // native_audit); every other saved plan is executed natively or refused, never
    // handed to an interpreter.
    match document["routine"].as_str() {
        Some("preparar") => crate::native_plan::execute(&document),
        Some("auditar" | "diagnosticar") if document["execution"] == "native" => {
            crate::native_audit::execute(&document)
        }
        _ => crate::native_plan::execute_explicit(&document),
    }
}

fn close(args: &[OsString]) -> Result<u8> {
    const USAGE: &str = "mr plan close [--repo DIR] [--force]";
    let mut args = args.iter();
    let mut repo = None;
    let mut force = false;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--repo") if repo.is_none() => {
                repo = Some(PathBuf::from(args.next().ok_or(USAGE)?));
            }
            Some("--force") if !force => force = true,
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(0);
            }
            _ => return Err(USAGE.into()),
        }
    }
    let repo = repo.map_or_else(std::env::current_dir, Ok)?;
    crate::native_plan::close(&repo, force)
}

pub fn generate(args: &[OsString]) -> Result<u8> {
    if args.first().is_some_and(|first| first == "close") {
        return close(&args[1..]);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn grok_command_is_always_sandboxed_in_the_reviewed_directory() {
        let temp = tempfile::tempdir().unwrap();
        let cwd = temp.path().to_str().unwrap();
        let plain = args(&["/opt/grok", cwd, "plan", "hola"]);
        let command = grok_command(&plain, temp.path()).unwrap();
        let rendered: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_str().unwrap())
            .collect();
        assert_eq!(
            rendered,
            [
                "-p",
                "hola",
                "--cwd",
                cwd,
                "--permission-mode",
                "plan",
                "--sandbox",
                "enabled"
            ]
        );
        let model = args(&["/opt/grok", cwd, "acceptEdits", "hola", "m1"]);
        let command = grok_command(&model, temp.path()).unwrap();
        assert!(command.get_args().any(|arg| arg == "m1"));
        for (values, expected) in [
            (
                &["/opt/grok", cwd, "plan"][..],
                "invalid Grok adapter request",
            ),
            (&["grok", cwd, "plan", "x"], "resolved grok executable"),
            (
                &["/opt/other", cwd, "plan", "x"],
                "resolved grok executable",
            ),
            (
                &["/opt/grok", "/", "plan", "x"],
                "does not match the reviewed worktree",
            ),
            (&["/opt/grok", cwd, "bypass", "x"], "permission or prompt"),
            (&["/opt/grok", cwd, "plan", ""], "permission or prompt"),
            (
                &["/opt/grok", cwd, "plan", "x", "--yolo"],
                "invalid Grok adapter model",
            ),
            (
                &["/opt/grok", cwd, "plan", "x", "a", "b"],
                "invalid Grok adapter model",
            ),
        ] {
            let error = grok_command(&args(values), temp.path())
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{values:?}: {error}");
        }
    }

    #[test]
    fn saved_plans_need_every_identity_field() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("plan.json");
        let plan = serde_json::json!({
            "version": 1, "repo": "/r", "intention": "i", "routine": "x", "harness": "h"
        });
        std::fs::write(&path, plan.to_string()).unwrap();
        load_plan(&path).unwrap();
        for (key, value) in [
            ("version", Value::from(2)),
            ("repo", Value::from("relative")),
            ("intention", Value::Null),
            ("routine", Value::Null),
            ("harness", Value::Null),
        ] {
            let mut changed = plan.clone();
            changed[key] = value;
            std::fs::write(&path, changed.to_string()).unwrap();
            let error = load_plan(&path).unwrap_err().to_string();
            assert!(error.contains("expected a saved operator plan"), "{key}");
        }
    }
}
