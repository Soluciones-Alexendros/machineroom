mod common;
use common::ClearEnv;
use serde_json::Value;
use std::process::Command;

const MR: &str = env!("CARGO_BIN_EXE_mr");

fn inspect(operation: &str) -> Value {
    let workspace = tempfile::tempdir().unwrap();
    let output = Command::new(MR)
        .args(["plan-operation", operation])
        .current_dir(workspace.path())
        .env_clear_keep_coverage()
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(workspace.path().read_dir().unwrap().count(), 0);
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn host_operations_expose_snapshot_requirements_without_attempting_execution() {
    let install = inspect("install");
    assert_eq!(install["operation_id"], "install");
    assert_eq!(install["outcome"], "blocked");
    assert_eq!(install["profile"], "operator-host");
    assert_eq!(install["scope"], "local-system");
    assert_eq!(install["requirements"]["approval"], "explicit-plan-digest");
    assert_eq!(install["requirements"]["snapshot"], "verified-existing");
    assert_eq!(install["requirements"]["recovery"], "verified-plan");
    assert_eq!(install["executor_available"], false);
    assert_eq!(
        install["policy_digest"],
        inspect("install")["policy_digest"]
    );

    let snapshot = inspect("create_snapshot");
    assert_eq!(snapshot["scope"], "snapshot-store");
    assert_eq!(snapshot["requirements"]["snapshot"], "create-verified");
    assert_eq!(snapshot["executor_available"], true);
    assert_ne!(install["policy_digest"], snapshot["policy_digest"]);
}

#[test]
fn publishing_requires_a_verified_destination_and_artifact_while_staying_blocked() {
    let publish = inspect("publish");
    assert_eq!(publish["profile"], "operator-external");
    assert_eq!(publish["scope"], "publication-destination");
    assert_eq!(publish["requirements"]["approval"], "explicit-plan-digest");
    assert_eq!(publish["requirements"]["artifact"], "verified-digest");
    assert_eq!(
        publish["requirements"]["destination"],
        "explicit-and-verified"
    );
    assert_eq!(publish["requirements"]["snapshot"], "not-required");
    assert_eq!(publish["executor_available"], true);
}

#[test]
fn every_operator_profile_in_the_registry_has_a_blocked_preflight() {
    let registry: Value =
        yaml_serde::from_str(include_str!("../../tools/execution/registry.yaml")).unwrap();
    for spec in registry["tools"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|tool| tool["operations"].as_array().unwrap())
    {
        let profile = &spec["sandbox"]["profile"];
        if profile == "operator-host" || profile == "operator-external" {
            let operation = spec["id"].as_str().unwrap();
            let result = inspect(operation);
            assert_eq!(result["profile"], *profile);
            assert_eq!(result["effect"], spec["effect"]);
            assert_eq!(result["outcome"], "blocked");
        }
    }

    assert_eq!(inspect("hygiene")["scope"], "git-repository");
    assert_eq!(inspect("clean_userspace_caches")["scope"], "user-cache");
}

#[test]
fn preflight_accepts_only_operator_profiles_and_no_extra_arguments() {
    for args in [
        &["plan-operation", "missing"][..],
        &["plan-operation", "init"],
        &["plan-operation", "publish", "--params", "-"],
    ] {
        let output = Command::new(MR)
            .args(args)
            .env_clear_keep_coverage()
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn exposed_native_handlers_and_real_host_blocks_are_explicit() {
    for operation in [
        "clean_package_cache",
        "clean_journal",
        "clean_orphans",
        "clean_needrestart",
    ] {
        let report = inspect(operation);
        assert_eq!(report["executor_available"], true, "{operation}: {report}");
        assert_eq!(report["scope"], "local-system");
        assert_eq!(report["requirements"]["snapshot"], "verified-existing");
        assert_eq!(report["requirements"]["approval"], "explicit-plan-digest");
    }
    for operation in [
        "update_firmware",
        "apply_hardening",
        "restore_snapshot",
        "install",
    ] {
        let report = inspect(operation);
        assert_eq!(report["executor_available"], false, "{operation}: {report}");
        assert!(
            report["required_checks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|check| check.as_str().unwrap().contains("requires_real_host")),
            "{operation}: {report}"
        );
    }
    let routine = inspect("clean_routine");
    assert_eq!(routine["executor_available"], false);
    assert!(
        routine["required_checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|check| check.as_str().unwrap().contains("composite routine"))
    );
}
