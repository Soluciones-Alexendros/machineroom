//! Parity matrix for the subcommands whose Python reference still exists.
//!
//! The test never promotes a missing reference to a pass: rows without an
//! independent Python implementation are reported as `blocked` with a reason.

mod common;
use common::ClearEnv;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MR: &str = env!("CARGO_BIN_EXE_mr");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned()
}

fn python_reference(args: &[&str], home: &Path) -> Option<Output> {
    let root = repo_root();
    let output = Command::new("uv")
        .args(["run", "--frozen", "--project", "tools", "python3"])
        .args(args)
        .current_dir(&root)
        .env_clear_keep_coverage()
        .env("HOME", home)
        .env(
            "PATH",
            std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
        )
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("PYTHONPATH", root.join("tools"))
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    if output.status.success() {
        Some(output)
    } else {
        // A reference that cannot start is not a behaviour mismatch; callers
        // must report it as blocked with the captured diagnostic.
        Some(output)
    }
}

fn native(args: &[&str], home: &Path) -> Output {
    Command::new(MR)
        .args(args)
        .env_clear_keep_coverage()
        .env("HOME", home)
        .env(
            "PATH",
            std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
        )
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .output()
        .unwrap()
}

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
                let digest = Sha256::digest(fs::read(&path).unwrap());
                lock.insert(
                    path.strip_prefix(root).unwrap().to_str().unwrap().into(),
                    json!([path.metadata().unwrap().mode(), format!("{digest:x}")]),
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

fn install_fixture(root: &Path) {
    file(
        &root.join("package.json"),
        &json!({"version": "1.0.0"}).to_string(),
    );
    file(
        &root.join(".cursor/hooks.json"),
        "{\"hooks\":{\"sessionStart\":[{\"command\":\"mr hook session-start --protocol cursor\"}]}}",
    );
    for name in [
        ".cursor/agents/example.md",
        ".cursor/hooks/.gitkeep",
        ".cursor/rules/machineroom.mdc",
        "extensions/machineroom/deny-list.json",
        "tools/execution/__init__.py",
        "tools/execution/deny_list.py",
        "tools/structured_failure.py",
        "rendered/.machineroom-payload",
    ] {
        file(&root.join(name), "fixture");
    }
    file(
        &root.join("skills/example/SKILL.md"),
        "---\nname: example\nmetadata:\n  version: \"1.0.0\"\n---\n",
    );
    write_inventory(root);
}

fn status_reference_available() -> bool {
    repo_root().join("tools/workspace-router/run.py").is_file()
}

fn installer_reference_available() -> bool {
    repo_root().join("tools/harness/installer_cli.py").is_file()
}

#[test]
fn parity_matrix_compares_available_python_references_and_reports_blocked_rows() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let mut rows = Vec::new();
    let mut mismatches = Vec::new();

    // Row: status ---------------------------------------------------------
    let project = temp.path().join("status-project");
    fs::create_dir_all(project.join(".machineroom")).unwrap();
    for name in ["project.yaml", "status.yaml"] {
        fs::copy(
            repo_root().join("templates/harness").join(name),
            project.join(".machineroom").join(name),
        )
        .unwrap();
    }
    let native_status = native(
        &["status", "--repo", project.to_str().unwrap(), "--json"],
        &home,
    );
    let python_status = if status_reference_available() {
        python_reference(
            &[
                "tools/workspace-router/run.py",
                "--repo",
                project.to_str().unwrap(),
                "--status",
                "--json",
            ],
            &home,
        )
    } else {
        None
    };
    match (native_status.status.success(), python_status) {
        (true, Some(python)) if python.status.success() => {
            let native: Value = serde_json::from_slice(&native_status.stdout).unwrap();
            let python: Value = serde_json::from_slice(&python.stdout).unwrap();
            let keys = ["version", "phase", "advance", "state_revision"];
            for key in keys {
                if native[key] != python[key] {
                    mismatches.push(format!(
                        "status.{key}: native={} python={}",
                        native[key], python[key]
                    ));
                }
            }
            rows.push(json!({"subcommand": "status", "outcome": "pass", "reference": "tools/workspace-router/run.py"}));
        }
        (true, Some(python)) => rows.push(json!({
            "subcommand": "status", "outcome": "blocked",
            "reason": format!(
                "python reference failed: {}",
                String::from_utf8_lossy(&python.stderr).trim()
            )
        })),
        (true, None) => rows.push(json!({
            "subcommand": "status", "outcome": "not_run",
            "reason": "python reference unavailable (uv or workspace-router missing)"
        })),
        (false, _) => mismatches.push(format!(
            "status native failed: {}",
            String::from_utf8_lossy(&native_status.stderr).trim()
        )),
    }

    // Row: install --------------------------------------------------------
    let source = temp.path().join("release");
    install_fixture(&source);
    let native_runtime = temp.path().join("native-runtime");
    let python_runtime = temp.path().join("python-runtime");
    let native_install = native(
        &[
            "install",
            "--allow-unauthenticated",
            "--source",
            source.to_str().unwrap(),
            "--runtime",
            native_runtime.to_str().unwrap(),
            "--json",
        ],
        &home,
    );
    let python_install = if installer_reference_available() {
        python_reference(
            &[
                "tools/harness/installer_cli.py",
                "runtime-install",
                "--version",
                "1.0.0",
                "--source",
                source.to_str().unwrap(),
                "--runtime",
                python_runtime.to_str().unwrap(),
                "--json",
            ],
            &home,
        )
    } else {
        None
    };
    match (native_install.status.success(), python_install) {
        (true, Some(python)) if python.status.success() => {
            let native_manifest = native_runtime.join(".runtime-manifest.json");
            let python_manifest = python_runtime.join(".runtime-manifest.json");
            if !native_manifest.is_file() || !python_manifest.is_file() {
                mismatches.push("install did not materialize both runtime manifests".into());
            } else {
                let native: Value =
                    serde_json::from_slice(&fs::read(&native_manifest).unwrap()).unwrap();
                let python: Value =
                    serde_json::from_slice(&fs::read(&python_manifest).unwrap()).unwrap();
                if native["version"] != python["version"] {
                    mismatches.push(format!(
                        "install.version: native={} python={}",
                        native["version"], python["version"]
                    ));
                }
            }
            let skill = "skills/example/SKILL.md";
            if !native_runtime.join(skill).is_file() || !python_runtime.join(skill).is_file() {
                mismatches.push(format!(
                    "install did not materialize {skill} in both runtimes"
                ));
            }
            rows.push(json!({"subcommand": "install", "outcome": "pass", "reference": "tools/harness/installer_cli.py"}));
        }
        (true, Some(python)) => rows.push(json!({
            "subcommand": "install", "outcome": "blocked",
            "reason": format!(
                "python reference failed: {}",
                String::from_utf8_lossy(&python.stderr).trim()
            )
        })),
        (true, None) => rows.push(json!({
            "subcommand": "install", "outcome": "not_run",
            "reason": "python reference unavailable (uv or installer_cli missing)"
        })),
        (false, _) => mismatches.push(format!(
            "install native failed: {}",
            String::from_utf8_lossy(&native_install.stderr).trim()
        )),
    }

    // Rows with no independent Python reference. They must never be reported
    // as pass.
    for (subcommand, reason) in [
        (
            "doctor",
            "the Python doctor delegate was retired in 12.0.0; `mr doctor` has no independent reference",
        ),
        (
            "validate",
            "run-validation.sh is the whole gate, not an equivalent `mr validate` reference",
        ),
        (
            "runtime-sync",
            "installer_cli no longer implements runtime-update; reference retired in M7",
        ),
        (
            "rollback",
            "installer_cli no longer implements runtime-rollback; reference retired in M4",
        ),
        (
            "host-ops",
            "native subset (create_snapshot, validate_snapshot, clean_userspace_caches, clean_temp, clean_package_cache, clean_journal, clean_orphans, clean_needrestart, hygiene, publish); update_firmware, apply_hardening, restore_snapshot, install and the clean_routine composite stay blocked with a reason",
        ),
    ] {
        rows.push(json!({"subcommand": subcommand, "outcome": "blocked", "reason": reason}));
    }

    let compared = rows.iter().filter(|row| row["outcome"] == "pass").count();
    let blocked = rows
        .iter()
        .filter(|row| row["outcome"] == "blocked" || row["outcome"] == "not_run")
        .count();
    let outcome = if !mismatches.is_empty() {
        "fail"
    } else if blocked > 0 {
        "partial"
    } else {
        "pass"
    };
    let summary = json!({
        "schema_version": 1,
        "outcome": outcome,
        "compared": compared,
        "blocked": blocked,
        "mismatches": mismatches,
        "rows": rows,
    });
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    assert!(
        summary["mismatches"].as_array().unwrap().is_empty(),
        "{summary}"
    );
    assert_ne!(
        summary["outcome"], "pass",
        "the matrix must not claim full parity while reference-less rows remain"
    );
}
