use super::*;
use std::os::unix::fs::symlink;

fn err(result: Result<impl Sized>) -> String {
    match result {
        Ok(_) => panic!("must fail"),
        Err(error) => error.to_string(),
    }
}

fn blocked_detail(operation: &str) -> &'static str {
    match profile(operation).unwrap() {
        Some(Profile::Blocked(detail)) => detail,
        _ => panic!("{operation} must be blocked"),
    }
}

#[test]
fn every_registry_operation_resolves_to_a_profile() {
    let registry: Value = yaml_serde::from_str(REGISTRY).unwrap();
    let mut seen = 0;
    for operation in registry["tools"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|tool| tool["operations"].as_array().unwrap())
    {
        let id = operation["id"].as_str().unwrap();
        let resolved = profile(id).unwrap().unwrap();
        // Nothing that mutates the host may run without the operator boundary.
        if matches!(
            operation["effect"].as_str().unwrap(),
            "mutate-host" | "communicate-external" | "access-secret"
        ) {
            assert!(
                matches!(resolved, Profile::Operator | Profile::Blocked(_)),
                "{id}"
            );
        }
        seen += 1;
    }
    assert!(seen > 20, "{seen}");
    assert!(profile("no_such_operation").unwrap().is_none());
}

#[test]
fn profiles_match_their_registered_class() {
    assert!(matches!(profile("init").unwrap(), Some(Profile::Init)));
    assert!(matches!(profile("plan").unwrap(), Some(Profile::Artifact)));
    assert!(matches!(
        profile("package").unwrap(),
        Some(Profile::Toolchain)
    ));
    assert!(matches!(
        profile("clean_temp").unwrap(),
        Some(Profile::Operator)
    ));
    assert!(matches!(
        profile("publish").unwrap(),
        Some(Profile::Operator)
    ));
    assert!(matches!(
        profile("validate_snapshot").unwrap(),
        Some(Profile::OperatorRead)
    ));
    assert_eq!(
        blocked_detail("integrate"),
        "operation requires a reviewed change executor"
    );
}

#[test]
fn listed_operations_follow_the_registry() {
    assert_eq!(
        artifact_operations().unwrap(),
        [
            "schema_write",
            "status_board",
            "specify",
            "plan",
            "tasks",
            "plan_self_change"
        ]
    );
    assert_eq!(
        toolchain_operations().unwrap(),
        ["local_gates", "red_green", "sbom_generate", "package"]
    );
}

#[test]
fn preflight_and_review_reject_operations_of_another_class() {
    assert!(err(operator_preflight("no_such_operation")).contains("unknown registered operation"));
    assert!(err(operator_preflight("validate_snapshot")).contains("no operator profile"));
    assert_eq!(
        operator_preflight("clean_temp").unwrap()["operation_id"],
        "clean_temp"
    );
    let repo = tempfile::tempdir().unwrap();
    let params = json!({});
    assert!(
        err(verify_review("clean_temp", repo.path(), &params)).contains("workspace review profile")
    );
    assert!(
        err(verify_review("no_such_operation", repo.path(), &params))
            .contains("unknown registered operation")
    );
    assert!(err(verify_operator("init", repo.path(), &params)).contains("operator profile"));
}

#[test]
fn requests_are_bounded_json() {
    assert_eq!(read_request(&br#"{"a":1}"#[..]).unwrap(), json!({"a": 1}));
    assert!(read_request(&b"{"[..]).is_err());
    let limit = 512 * 1024;
    let exact = format!("\"{}\"", "a".repeat(limit - 2));
    assert!(read_request(exact.as_bytes()).is_ok());
    let over = format!("\"{}\"", "a".repeat(limit - 1));
    assert!(err(read_request(over.as_bytes())).contains("exceeds the input limit"));
}

#[test]
fn run_reports_rejections_as_blocked_before_starting_a_sandbox() {
    let repo = tempfile::tempdir().unwrap();
    for (operation, params, detail) in [
        (
            "no_such_operation",
            json!({}),
            "unknown registered operation",
        ),
        ("init", json!({"extra": 1}), "takes no parameters"),
        ("package", json!([]), "takes no parameters"),
        ("plan", json!({"name": "a.md"}), "expected name and content"),
        ("integrate", json!({}), "reviewed change executor"),
        ("clean_temp", json!([]), "must be an object"),
    ] {
        let report = run(operation, repo.path(), &params).unwrap();
        assert_eq!(report["outcome"], "blocked", "{operation}");
        assert!(
            report["detail"].as_str().unwrap().contains(detail),
            "{operation}: {report}"
        );
    }
    let report = run_init(Path::new("/")).unwrap();
    assert!(
        report["detail"]
            .as_str()
            .unwrap()
            .contains("below the filesystem root"),
        "{report}"
    );
    assert_eq!(repo.path().read_dir().unwrap().count(), 0);
}

#[test]
fn internal_entry_points_refuse_direct_invocation() {
    let repo = tempfile::tempdir().unwrap();
    for operation in ["no_such_operation", "clean_temp", "integrate"] {
        assert!(
            err(run_in_scope(repo.path(), "0:0", operation))
                .contains("no executable workspace profile")
        );
        assert!(
            err(publish_toolchain_artifact(operation)).contains("no executable toolchain profile")
        );
    }
    assert!(err(run_in_guest("init")).contains("requires /work"));
    assert!(err(publish_toolchain_artifact("package")).contains("requires /work"));
}

#[test]
fn state_directories_must_be_real() {
    let temp = tempfile::tempdir().unwrap();
    let state = temp.path().join("state");
    real_directory(&state).unwrap();
    real_directory(&state).unwrap();
    assert!(state.is_dir());
    let link = temp.path().join("link");
    symlink(&state, &link).unwrap();
    assert!(err(real_directory(&link)).contains("expected a real directory"));
    assert!(real_directory(&temp.path().join("missing/child")).is_err());
}

#[test]
fn defaults_are_written_once_and_never_through_a_link() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    write_if_missing(dir, "project.yaml", "first").unwrap();
    write_if_missing(dir, "project.yaml", "second").unwrap();
    assert_eq!(fs::read(dir.join("project.yaml")).unwrap(), b"first");
    symlink(dir.join("elsewhere"), dir.join("status.yaml")).unwrap();
    assert!(err(write_if_missing(dir, "status.yaml", "x")).contains("expected a regular file"));
    assert!(!dir.join("elsewhere").exists());
    // No temporary file is left behind.
    assert_eq!(dir.read_dir().unwrap().count(), 2);
}

#[test]
fn artifact_requests_reject_malformed_input_and_symlinked_state() {
    let invalid = [
        json!([]),
        json!({"name": 1, "content": "x"}),
        json!({"name": "a.md", "content": 1}),
        json!({"name": ".md", "content": "x"}),
        json!({"name": "Upper.md", "content": "x"}),
        json!({"name": format!("{}.md", "a".repeat(81)), "content": "x"}),
        json!({"name": "a.md", "content": "  "}),
        json!({"name": "a.md", "content": "a\0b"}),
        json!({"name": "a.md", "content": "a".repeat(64 * 1024 + 1)}),
    ];
    for params in &invalid {
        assert!(
            artifacts::Request::validate("plan", params).is_err(),
            "{params}"
        );
    }
    let valid = json!({"name": "a.md", "content": "x"});
    assert!(err(artifacts::Request::validate("init", &valid)).contains("no artifact destination"));

    let temp = tempfile::tempdir().unwrap();
    let root = File::open(temp.path()).unwrap();
    artifacts::directory(&root, c"plans").unwrap();
    artifacts::directory(&root, c"plans").unwrap();
    symlink("/tmp", temp.path().join("linked")).unwrap();
    assert!(artifacts::directory(&root, c"linked").is_err());
}

fn finished(code: i32, stdout: &str, stderr: &str) -> Output {
    use std::os::unix::process::ExitStatusExt;
    Output {
        status: std::process::ExitStatus::from_raw(code << 8),
        stdout: stdout.into(),
        stderr: stderr.into(),
    }
}

#[test]
fn a_failed_scope_is_blocked_with_its_exit_code() {
    let result = scope_result(
        "init",
        Path::new("/project"),
        None,
        &finished(124, "", " timed out\n"),
    )
    .unwrap();
    assert_eq!(
        result,
        json!({
            "outcome": "blocked", "operation_id": "init",
            "detail": "timed out", "returncode": 124,
        })
    );
}

#[test]
fn successful_scopes_report_their_artifact() {
    let repo = Path::new("/project");
    let plain = scope_result("local_gates", repo, None, &finished(0, "ignored", "")).unwrap();
    assert_eq!(
        plain,
        json!({"outcome": "succeeded", "operation_id": "local_gates", "repo": "/project"})
    );
    let path = PathBuf::from(".machineroom/plans/a.md");
    let written = scope_result("plan", repo, Some(path), &finished(0, "", "")).unwrap();
    assert_eq!(written["artifact"], ".machineroom/plans/a.md");
    let export = json!({"artifact": "x.json", "sha256": "ab", "bytes": 3, "extra": true});
    let exported = scope_result(
        "sbom_generate",
        repo,
        None,
        &finished(0, &export.to_string(), ""),
    )
    .unwrap();
    assert_eq!(exported["sha256"], "ab");
    assert_eq!(exported["bytes"], 3);
    assert!(exported.get("extra").is_none());
}

#[test]
fn exports_without_a_complete_description_are_errors() {
    let repo = Path::new("/project");
    for stdout in ["", "not json", r#"{"artifact": "x", "sha256": "ab"}"#] {
        assert!(scope_result("package", repo, None, &finished(0, stdout, "")).is_err());
    }
}
