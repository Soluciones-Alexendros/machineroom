//! M2 CLI contract: `mr install/update/uninstall` and the deprecated shims.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn write_inventory(root: &Path) {
    fn inventory(dir: &Path, root: &Path, lock: &mut BTreeMap<String, Value>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                inventory(&path, root, lock);
            } else if path != root.join("machineroom.lock") {
                let mode = path.metadata().unwrap().mode();
                let digest = Sha256::digest(fs::read(&path).unwrap());
                lock.insert(
                    path.strip_prefix(root).unwrap().to_str().unwrap().into(),
                    json!([mode, format!("{digest:x}")]),
                );
            }
        }
    }
    let mut lock = BTreeMap::new();
    inventory(root, root, &mut lock);
    file(
        &root.join("machineroom.lock"),
        &json!({"schema_version": 1, "files": lock}).to_string(),
    );
}

fn fixture(root: &Path, version: &str) {
    file(
        &root.join("package.json"),
        &json!({"version": version}).to_string(),
    );
    file(
        &root.join(".cursor/hooks.json"),
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"python3 .cursor/hooks/start.py\"}]}}",
    );
    for name in [
        ".cursor/agents/example.md",
        ".cursor/agents/mr-verifier.md",
        ".cursor/hooks/start.py",
        ".cursor/hooks/shell_gate.py",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
    ] {
        file(&root.join(name), version);
    }
    file(
        &root.join("skills/example/SKILL.md"),
        &format!("---\nname: example\nmetadata:\n  version: \"{version}\"\n---\n"),
    );
    write_inventory(root);
}

fn mr(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mr"));
    command.env_clear().env("HOME", home);
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    command
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "invalid JSON ({error}): stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn install_and_update_flag_parsing_exits_two_without_writing() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let repo = home.join("repo");
    let cases: &[&[&str]] = &[
        &["install", "--harness", "bogus"],
        &["install", "--harness", "codex", "--components", "nope"],
        &["install", "--harness", "codex", "--components", "full"],
        &["install", "--harness", "codex", "--repo", "x", "--user"],
        &["uninstall", "--user"],
        &["uninstall", "--repo", "x"],
        &["update", "--channel", "bogus"],
        &["update", "--check", "--apply"],
    ];
    for args in cases {
        let output = mr(home).args(*args).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(2),
            "expected usage error for {args:?}; stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert!(!home.join(".machineroom").exists());
    assert!(!repo.exists());
    assert!(!home.join(".local").exists());
}

#[test]
fn install_materializes_harness_packages_and_reports_json() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    let runtime = home.join("runtime");
    let repo = home.join("project");
    fixture(&source, "1.0.0");

    let output = mr(home)
        .args(["install", "--source"])
        .arg(&source)
        .args(["--runtime"])
        .arg(&runtime)
        .args(["--harness", "codex", "--repo"])
        .arg(&repo)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report = json(&output);
    assert_eq!(report["status"], "ok");
    assert_eq!(report["harnesses"]["codex"]["status"], "ok");
    assert_eq!(report["runtime"]["version"], "1.0.0");
    assert!(runtime.join(".runtime-manifest.json").is_file());
    let skill = repo.join(".agents/skills/example");
    assert!(skill.is_dir() && !skill.is_symlink());
    assert!(skill.join("SKILL.md").is_file());
    assert!(skill.join(".machineroom-skill.json").is_file());
    assert!(repo.join(".agents/.machineroom-install.json").is_file());
}

#[test]
fn install_verify_and_user_scope_materialize_packages() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    let runtime = home.join("runtime");
    fixture(&source, "1.0.0");

    let output = mr(home)
        .args(["install", "--source"])
        .arg(&source)
        .args(["--runtime"])
        .arg(&runtime)
        .args(["--harness", "grok-build", "--user", "--verify", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report = json(&output);
    assert_eq!(report["verify"]["outcome"], "pass", "{report}");
    assert!(home.join(".cursor/hooks.json").is_file());
    assert!(home.join(".cursor/agents/example.md").is_file());
    assert!(
        home.join(".cursor/skills/example/.machineroom-skill.json")
            .is_file()
    );
    assert!(!home.join(".cursor/rules/machineroom.mdc").exists());
}

#[test]
fn failed_harness_install_rolls_back_but_keeps_runtime() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    let runtime = home.join("runtime");
    let repo = home.join("project");
    fixture(&source, "1.0.0");
    file(
        &repo.join(".agents/skills/example/SKILL.md"),
        "# user skill\n",
    );

    let output = mr(home)
        .args(["install", "--source"])
        .arg(&source)
        .args(["--runtime"])
        .arg(&runtime)
        .args(["--harness", "codex", "--repo"])
        .arg(&repo)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let report = json(&output);
    assert_eq!(report["status"], "failed");
    assert!(
        report["failure"]["detail"]
            .as_str()
            .unwrap()
            .contains("conflict"),
        "{report}"
    );
    assert!(!repo.join(".agents/.machineroom-install.json").exists());
    assert_eq!(
        fs::read_to_string(repo.join(".agents/skills/example/SKILL.md")).unwrap(),
        "# user skill\n"
    );
    // The runtime itself stays complete; only the harness install was rejected.
    assert!(runtime.join(".runtime-manifest.json").is_file());
    assert!(!home.join(".machineroom").exists());
}

#[test]
fn install_without_python_succeeds() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    let runtime = home.join("runtime");
    let repo = home.join("project");
    fixture(&source, "1.0.0");

    let output = mr(home)
        .env("PATH", "/nonexistent")
        .args(["install", "--source"])
        .arg(&source)
        .args(["--runtime"])
        .arg(&runtime)
        .args(["--harness", "codex", "--repo"])
        .arg(&repo)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report = json(&output);
    assert_eq!(report["status"], "ok");
    assert!(runtime.join(".runtime-manifest.json").is_file());
    assert!(repo.join(".agents/skills/example/SKILL.md").is_file());
}

#[test]
fn update_check_resolves_the_release_without_writing_the_runtime() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    fixture(&source, "1.0.0");
    let archive_name = "machineroom-1.0.0.tar.gz";
    let archive = home.join(archive_name);
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        File::create(&archive).unwrap(),
        flate2::Compression::fast(),
    ));
    tar.append_dir_all("machineroom-1.0.0", &source).unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    file(
        &home.join("SHA256SUMS"),
        &format!(
            "{:x}  {archive_name}\n",
            Sha256::digest(fs::read(&archive).unwrap())
        ),
    );
    let bin = home.join("bin/gh");
    file(
        &bin,
        r#"#!/bin/sh
case "$1" in
  release)
    while [ "$1" != --dir ]; do shift; done
    /usr/bin/cp "$FIXTURE/machineroom-1.0.0.tar.gz" "$FIXTURE/SHA256SUMS" "$2"
    ;;
  attestation) exit 0 ;;
  *) exit 3 ;;
esac
"#,
    );
    fs::set_permissions(&bin, Permissions::from_mode(0o700)).unwrap();

    let output = mr(home)
        .env("PATH", home.join("bin"))
        .env("FIXTURE", home)
        .args(["update", "--check", "--version", "1.0.0", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report = json(&output);
    assert_eq!(report["status"], "simulated");
    assert!(!home.join(".machineroom").exists());
    assert!(!home.join(".local/share/machineroom").exists());
}

#[test]
fn uninstall_dry_run_and_apply_remove_only_manifested_resources() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    let runtime = home.join("runtime");
    let project = home.join("project");
    fixture(&source, "1.0.0");
    let install = mr(home)
        .args(["install", "--source"])
        .arg(&source)
        .args(["--runtime"])
        .arg(&runtime)
        .args(["--harness", "codex", "--repo"])
        .arg(&project)
        .arg("--json")
        .output()
        .unwrap();
    assert!(install.status.success(), "{install:?}");
    let target = project.join(".agents");
    file(&target.join("skills/foreign/keep.txt"), "keep");

    let dry = mr(home)
        .env("PATH", "/nonexistent")
        .args(["uninstall", "--harness", "codex", "--repo"])
        .arg(&project)
        .args(["--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(dry.status.success());
    let report = json(&dry);
    assert_eq!(report["harnesses"]["codex"]["dry_run"], true);
    assert!(
        report["harnesses"]["codex"]["removed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "example")
    );
    assert!(target.join("skills/example").is_dir());

    let apply = mr(home)
        .env("PATH", "/nonexistent")
        .args(["uninstall", "--harness", "codex", "--repo"])
        .arg(&project)
        .arg("--json")
        .output()
        .unwrap();
    assert!(apply.status.success());
    assert!(!target.join("skills/example").exists());
    assert!(!target.join(".machineroom-install.json").exists());
    assert!(target.join("skills/foreign/keep.txt").is_file());

    let runtime_dry = mr(home)
        .args(["uninstall", "--runtime"])
        .arg(&runtime)
        .args(["--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(runtime_dry.status.success());
    assert_eq!(json(&runtime_dry)["runtime"]["status"], "simulated");
    assert!(runtime.is_dir());

    let runtime_apply = mr(home)
        .args(["uninstall", "--runtime"])
        .arg(&runtime)
        .arg("--json")
        .output()
        .unwrap();
    assert!(runtime_apply.status.success());
    assert!(!runtime.exists());
}

#[test]
fn uninstall_refuses_unregistered_directories() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let stray = home.join("stray");
    file(&stray.join("notes.txt"), "operator data");
    let output = mr(home)
        .args(["uninstall", "--runtime"])
        .arg(&stray)
        .arg("--json")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(json(&output)["runtime"]["status"], "absent");
    assert!(stray.join("notes.txt").is_file());
}

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}

#[test]
fn retired_mr_core_py_fails_without_running_python() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    for (value, expected) in [
        ("py", "MR_CORE=py is retired"),
        ("bogus", "MR_CORE must be rs"),
    ] {
        let output = mr(home)
            .args(["status", "--repo"])
            .arg(home)
            .env("MR_CORE", value)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(expected),
            "unexpected stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn deprecated_shims_strict_mode_exits_two_with_the_new_command() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let project = home.join("project");
    let root = repo_root();
    let version =
        serde_json::from_str::<Value>(&fs::read_to_string(root.join("package.json")).unwrap())
            .unwrap()["version"]
            .as_str()
            .unwrap()
            .to_owned();
    let cases: &[(&str, Vec<&str>, &str)] = &[
        ("machineroom", vec!["status"], "mr status"),
        (
            "machineroom-install",
            vec!["runtime-update", "--latest"],
            "mr runtime-sync",
        ),
        (
            "machineroom-install",
            vec!["harness-install", "--harness", "codex"],
            "mr install --harness codex",
        ),
        (
            "scripts/install.sh",
            vec!["--harness", "codex", "--repo", "PROJECT"],
            "mr install --harness codex",
        ),
        (
            "scripts/install-cursor.sh",
            vec!["--target", "PROJECT"],
            "mr install --harness grok-build",
        ),
        (
            "scripts/install-opencode.sh",
            vec!["--target", "PROJECT"],
            "mr install --harness opencode",
        ),
        (
            "scripts/bootstrap.sh",
            vec![
                "--version",
                "VERSION",
                "--harness",
                "codex",
                "--target",
                "PROJECT",
            ],
            "mr install --version",
        ),
        (
            "scripts/runtime-sync.sh",
            vec!["update", "--latest"],
            "mr update",
        ),
    ];
    for (script, args, expected) in cases {
        let args: Vec<String> = args
            .iter()
            .map(|arg| match *arg {
                "PROJECT" => project.to_str().unwrap().to_owned(),
                "VERSION" => version.clone(),
                other => other.to_owned(),
            })
            .collect();
        let output = Command::new("bash")
            .arg(root.join(script))
            .args(&args)
            .env("HOME", home)
            .env("MR_SHIM_STRICT", "1")
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(2),
            "{script} {args:?} must exit 2; stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("deprecated: use") && stderr.contains(expected),
            "{script}: expected 'deprecated: use ... {expected}' in {stderr}"
        );
    }
    assert!(!project.exists());
}
