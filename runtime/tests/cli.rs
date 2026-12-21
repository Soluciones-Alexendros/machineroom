//! M2 CLI contract: `mr install/update/uninstall` and the deprecated shims.

mod common;
use common::ClearEnv;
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
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}]}}",
    );
    for name in [
        ".cursor/agents/example.md",
        ".cursor/agents/mr-verifier.md",
        ".cursor/hooks/.gitkeep",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
        "rendered/.machineroom-payload",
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
    command.env_clear_keep_coverage().env("HOME", home);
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
        .args(["install", "--allow-unauthenticated", "--source"])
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
        .args(["install", "--allow-unauthenticated", "--source"])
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
        .args(["install", "--allow-unauthenticated", "--source"])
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
        .args(["install", "--allow-unauthenticated", "--source"])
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
        .args(["install", "--allow-unauthenticated", "--source"])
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
fn retired_mr_core_fails_without_running_python() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    for value in ["py", "rs", "bogus"] {
        let output = mr(home)
            .args(["status", "--repo"])
            .arg(home)
            .env("MR_CORE", value)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("MR_CORE was retired in 11.0.0"),
            "unexpected stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// 12.0.0 retired every legacy entry point (N5): `mr` is the only command. This gate
/// fails if any of them is reintroduced next to the binary.
#[test]
fn legacy_entry_points_stay_retired() {
    let root = repo_root();
    for path in [
        "machineroom",
        "machineroom-install",
        "scripts/install.sh",
        "scripts/install-cursor.sh",
        "scripts/install-opencode.sh",
        "scripts/bootstrap.sh",
        "scripts/runtime-sync.sh",
        "tools/harness/doctor.py",
    ] {
        assert!(
            !root.join(path).exists(),
            "{path} was retired in 12.0.0; use `mr` instead"
        );
    }
}

#[test]
fn install_all_materializes_one_catalog_for_every_client() {
    let temp = tempdir().unwrap();
    let home = temp.path();
    let source = home.join("source");
    let runtime = home.join("runtime");
    fixture(&source, "1.0.0");
    for agent in ["example", "mr-verifier"] {
        file(
            &source.join(format!(".cursor/agents/{agent}.md")),
            &format!("---\nname: {agent}\ndescription: {agent}\nreadonly: true\n---\n# {agent}\n"),
        );
    }
    file(
        &source.join("rendered/claude-code/skills/example/SKILL.md"),
        "---\nname: example\nmetadata:\n  version: \"1.0.0\"\n---\n# Claude\n",
    );
    file(
        &source.join("rendered/claude-code/agents/mr-verifier.md"),
        "---\nname: mr-verifier\n---\n",
    );
    file(
        &source.join("rendered/claude-code/rules/machineroom.md"),
        "# rules\n",
    );
    file(
        &source.join("rendered/claude-code/mcp.json"),
        r#"{"mcpServers":{"machineroom":{"command":"mr-mcp","args":["--repo","."]}}}"#,
    );
    write_inventory(&source);

    let output = mr(home)
        .args(["install", "--allow-unauthenticated", "--source"])
        .arg(&source)
        .args(["--runtime"])
        .arg(&runtime)
        .args(["--harness", "all", "--user", "--verify", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report = json(&output);
    let harnesses = report["harnesses"].as_object().unwrap();
    assert_eq!(
        harnesses.keys().cloned().collect::<Vec<_>>(),
        ["claude-code", "opencode"],
        "{report}"
    );
    assert_eq!(report["harnesses"]["claude-code"]["components"], "full");
    assert_eq!(report["harnesses"]["opencode"]["components"], "config");
    assert_eq!(report["verify"]["outcome"], "pass", "{report}");
    assert!(home.join(".claude/skills/example/SKILL.md").is_file());
    assert!(
        home.join(".config/opencode/agents/mr-verifier.md")
            .is_file()
    );
    assert!(!home.join(".config/opencode/skills/example").exists());
    assert!(!home.join(".cursor").exists());
    assert!(!home.join(".agents").exists());
}
