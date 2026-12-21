//! Regressions for code the #138 rebase orphaned (N16, N20): `mr route` and the native
//! `auditar` / `diagnosticar` routines existed in `router.rs` / `native_audit.rs` but
//! no module declared them, so `mr route` did not exist (the grok-build
//! `route_context` hook always reported "no catalog match") and both routines ended
//! `blocked`.
mod common;
use common::ClearEnv;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}

fn run(binary: &Path, home: &Path, cwd: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(binary);
    command
        .env_clear_keep_coverage()
        .env("HOME", home)
        .current_dir(cwd);
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    command.args(args).output().unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "{error}: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn names(report: &Value) -> Vec<String> {
    report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn route_ranks_the_checkout_catalog() {
    let temp = TempDir::new().unwrap();
    let output = run(
        Path::new(env!("CARGO_BIN_EXE_mr")),
        temp.path(),
        &repo_root(),
        &["route", "limpia mi sistema Arch", "--json"],
    );
    assert!(output.status.success(), "{output:?}");
    let report = json(&output);
    assert_eq!(report["outcome"], "pass", "{report}");
    assert_eq!(names(&report)[0], "local-maintenance", "{report}");
}

/// The grok-build hook runs `<runtime>/bin/mr route ... --context` from a consumer
/// project that has no `skills/`: the catalog comes from the runtime, the context from
/// the project.
#[test]
fn route_from_a_consumer_project_uses_the_runtime_catalog() {
    let temp = TempDir::new().unwrap();
    let runtime = temp.path().join("runtime");
    copy_tree(&repo_root().join("skills"), &runtime.join("skills"));
    fs::copy(
        repo_root().join("package.json"),
        runtime.join("package.json"),
    )
    .unwrap();
    fs::create_dir_all(runtime.join("bin")).unwrap();
    let binary = runtime.join("bin/mr");
    fs::copy(env!("CARGO_BIN_EXE_mr"), &binary).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
    let project = temp.path().join("project");
    fs::create_dir_all(project.join(".machineroom")).unwrap();
    fs::write(
        project.join(".machineroom/status.yaml"),
        "phase: VALIDATE\n",
    )
    .unwrap();

    let output = run(
        &binary,
        temp.path(),
        &project,
        &["route", "--context", "--json", "--top", "3"],
    );
    assert!(output.status.success(), "{output:?}");
    let report = json(&output);
    assert!(
        names(&report).contains(&"plan-testing".to_owned()),
        "{report}"
    );
    assert!(
        report["signals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|signal| signal == "phase:VALIDATE"),
        "{report}"
    );

    // Without any catalog the command fails with a reason instead of guessing.
    let bare = temp.path().join("bare/bin");
    fs::create_dir_all(&bare).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_mr"), bare.join("mr")).unwrap();
    let output = run(
        &bare.join("mr"),
        temp.path(),
        &project,
        &["route", "x", "--json"],
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no skill catalog"));
}

#[test]
fn audit_routine_plans_and_runs_natively() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("README.md"), "# demo\n").unwrap();
    git(&repo, &["add", "README.md"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let plan = temp.path().join("plan.json");
    let mr = Path::new(env!("CARGO_BIN_EXE_mr"));

    let generated = run(
        mr,
        temp.path(),
        &repo,
        &[
            "plan",
            "audita el repositorio",
            "--repo",
            repo.to_str().unwrap(),
            "--out",
            plan.to_str().unwrap(),
        ],
    );
    assert!(generated.status.success(), "{generated:?}");
    let document: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    assert_eq!(document["routine"], "auditar");
    assert_eq!(document["execution"], "native");

    let executed = run(mr, temp.path(), &repo, &["run", plan.to_str().unwrap()]);
    assert_ne!(executed.status.code(), Some(3), "{executed:?}");
    let report = json(&executed);
    assert!(matches!(report["outcome"].as_str(), Some("pass" | "fail")));
    assert!(Path::new(report["scan_json"].as_str().unwrap()).is_file());
    assert!(!report["checks"].as_array().unwrap().is_empty());
    // The audit observes the project; it never writes into it.
    assert!(!repo.join(".machineroom").exists());
}

#[test]
fn diagnose_routine_runs_natively_against_the_binary_runtime() {
    let temp = TempDir::new().unwrap();
    let plan = temp.path().join("plan.json");
    let mr = Path::new(env!("CARGO_BIN_EXE_mr"));
    let generated = run(
        mr,
        temp.path(),
        temp.path(),
        &[
            "plan",
            "diagnostica la instalación de skills en grok",
            "--out",
            plan.to_str().unwrap(),
        ],
    );
    assert!(generated.status.success(), "{generated:?}");
    let executed = run(
        mr,
        temp.path(),
        temp.path(),
        &["run", plan.to_str().unwrap()],
    );
    // The test binary lives in target/, not in an installed runtime: the diagnosis
    // runs and reports `fail` with its evidence instead of ending `blocked`.
    assert_ne!(executed.status.code(), Some(3), "{executed:?}");
    let report = json(&executed);
    assert!(report["runtime"].is_string(), "{report}");
    assert!(report["catalog"].is_object(), "{report}");
}
