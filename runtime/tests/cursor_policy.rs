//! N17: a remote Cursor agent that dies before any shell step says nothing about the
//! installed `beforeShellExecution` hook. The level-C probe reports `blocked`, never
//! `fail`, so a flaky remote run is not read as a policy regression.
mod common;
use common::ClearEnv;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn agent(dir: &Path, policy_exit: u8) {
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo 2026.12.01 ;;\n  --list-models) echo fixture-model ;;\n  *) exit {policy_exit} ;;\nesac\n"
    );
    let path = dir.join("agent");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn policy_check(policy_exit: u8) -> Value {
    let temp = TempDir::new().unwrap();
    let bin = temp.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    agent(&bin, policy_exit);
    let target = temp.path().join("project");
    fs::create_dir_all(target.join(".cursor")).unwrap();
    fs::write(
        target.join(".cursor/hooks.json"),
        "{\"version\":1,\"hooks\":{}}",
    )
    .unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let output = Command::new(env!("CARGO_BIN_EXE_mr"))
        .env_clear_keep_coverage()
        .env("HOME", temp.path())
        .env("PATH", path)
        .args(["doctor", "--harness", "cursor", "--native", "--json"])
        .arg("--target")
        .arg(&target)
        .arg("--source")
        .arg(root)
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["id"] == "cursor-native-policy")
        .unwrap_or_else(|| panic!("no policy check: {report}"))
        .clone()
}

#[test]
fn remote_agent_failure_blocks_the_policy_probe() {
    let check = policy_check(1);
    assert_eq!(check["outcome"], "blocked", "{check}");
    assert!(
        check["detail"]
            .as_str()
            .unwrap()
            .contains("not a policy verdict"),
        "{check}"
    );
}

#[test]
fn agent_that_ran_without_invoking_the_hook_still_fails() {
    let check = policy_check(0);
    assert_eq!(check["outcome"], "fail", "{check}");
    assert!(
        check["detail"]
            .as_str()
            .unwrap()
            .contains("did not invoke the policy probe"),
        "{check}"
    );
}
