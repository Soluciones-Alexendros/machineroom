//! `mr __plan-worker`: each operation with a valid request and with the requests it must refuse.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn raw(input: &[u8]) -> Result<Value, String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mr"))
        .arg("__plan-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    if output.status.success() {
        Ok(serde_json::from_slice(&output.stdout).unwrap())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    }
}

fn call(operation: &str, mut fields: Value) -> Result<Value, String> {
    fields["operation"] = json!(operation);
    raw(fields.to_string().as_bytes())
}

fn refused(operation: &str, fields: Value, expected: &str) {
    let error = call(operation, fields.clone()).expect_err(&format!("{operation} {fields}"));
    assert!(error.contains(expected), "{operation} {fields}: {error}");
}

fn edited(base: &Value, pointer: &str, value: Value) -> Value {
    let mut copy = base.clone();
    match copy.pointer_mut(pointer) {
        Some(slot) => *slot = value,
        None => copy[pointer.trim_start_matches('/')] = value,
    }
    copy
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=test", "-c", "user.email=test@local"])
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

/// Repository plus the canonical temporary root that owns its worktrees.
struct Fixture {
    _temp: tempfile::TempDir,
    repo: PathBuf,
    root: PathBuf,
    head: String,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let (repo, root) = (base.join("repo"), base.join("root"));
        fs::create_dir(&repo).unwrap();
        fs::create_dir(&root).unwrap();
        git(&repo, &["init", "-q"]);
        fs::write(repo.join("kept.txt"), "one\n").unwrap();
        fs::write(repo.join("removed.txt"), "old\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        let head = git(&repo, &["rev-parse", "HEAD"]);
        Self {
            _temp: temp,
            repo,
            root,
            head,
        }
    }

    fn request(&self, name: &str) -> Value {
        json!({
            "repo": self.repo, "temp_root": self.root, "name": name, "base_revision": self.head
        })
    }

    fn worktree(&self, name: &str) -> PathBuf {
        assert_eq!(
            call("create_worktree", self.request(name)).unwrap(),
            Value::Null
        );
        self.root.join(name)
    }
}

#[test]
fn malformed_requests_are_refused() {
    assert!(raw(b"{").is_err());
    refused("launch", json!({}), "unknown plan worker operation");
    assert!(raw(b"{}").unwrap_err().contains("operation"));
    let oversized = vec![b' '; 8 * 1024 * 1024 + 1];
    assert!(raw(&oversized).unwrap_err().contains("exceeds input limit"));
}

#[test]
fn graph_operations_reject_ambiguous_plans() {
    let plan = json!({
        "tasks": [{"id": "a", "depends_on": []}, {"id": "b", "depends_on": ["a"]}],
        "states": {"a": "pending", "b": "pending"}, "running": [], "max_parallel": 2
    });
    assert_eq!(call("waves", plan.clone()).unwrap(), json!([["a"], ["b"]]));
    assert_eq!(call("admit", plan.clone()).unwrap(), json!(["a"]));
    for (pointer, value, expected) in [
        ("/tasks", json!(null), "missing tasks"),
        ("/tasks/1/id", json!("a"), "duplicate task id"),
        ("/tasks/1/id", json!(3), "missing or invalid id"),
        (
            "/tasks/1/depends_on",
            json!(null),
            "missing task dependencies",
        ),
        ("/tasks/1/depends_on", json!([1]), "invalid dependency"),
        ("/tasks/1/depends_on", json!(["z"]), "unknown dependency: z"),
        ("/tasks/0/depends_on", json!(["b"]), "dependency cycle"),
    ] {
        refused("waves", edited(&plan, pointer, value), expected);
    }
    for (pointer, value, expected) in [
        ("/states", json!(null), "missing scheduler states"),
        ("/states", json!({"a": "pending"}), "task not initialized"),
        ("/running", json!(null), "missing in-flight tasks"),
        ("/max_parallel", json!(0), "between 1 and 8"),
        ("/max_parallel", json!(9), "between 1 and 8"),
    ] {
        refused("admit", edited(&plan, pointer, value), expected);
    }
}

#[test]
fn outcome_never_passes_an_incomplete_plan() {
    for (states, cancelled, expected) in [
        (json!(["succeeded", "succeeded"]), false, "pass"),
        (json!([]), false, "blocked"),
        (json!(["succeeded", "pending"]), false, "blocked"),
        (json!(["succeeded", "blocked"]), false, "blocked"),
        (json!(["succeeded", "cancelled"]), false, "cancelled"),
        (json!(["succeeded", "succeeded"]), true, "cancelled"),
        (json!(["failed", "cancelled"]), true, "failed"),
    ] {
        let request = json!({"states": states, "cancelled": cancelled});
        assert_eq!(
            call("outcome", request.clone()).unwrap(),
            expected,
            "{request}"
        );
    }
    refused("outcome", json!({}), "missing scheduler states");
}

fn status() -> Value {
    json!({
        "schema_version": 2, "tasks": {}, "active_plan": null, "plan_digest": "",
        "state_revision": 0, "advance": 0, "history": [], "phase": "DEFINE"
    })
}

fn activation() -> Value {
    json!({
        "status": status(), "updated_at": "T1",
        "plan": {"plan_id": "p", "path": "plan.md", "base_revision": "r", "digest": "d"},
        "tasks": [
            {"id": "a", "phase": "DEFINE", "depends_on": []},
            {"id": "b", "phase": "SCHEMAS", "depends_on": ["a"]}
        ]
    })
}

#[test]
fn activation_binds_one_plan() {
    let request = activation();
    let active = call("activate", request.clone()).unwrap();
    assert_eq!(active["state_revision"], 1);
    assert_eq!(
        active["tasks"]["b"],
        json!({"state": "pending", "depends_on": ["a"]})
    );
    let again = edited(&request, "/status", active.clone());
    assert_eq!(call("activate", again.clone()).unwrap(), active);
    refused(
        "activate",
        edited(&again, "/plan/digest", json!("other")),
        "another active plan",
    );
    for (pointer, value, expected) in [
        ("/status/schema_version", json!(1), "invalid task status"),
        (
            "/status/state_revision",
            json!(-1),
            "invalid status counter",
        ),
        (
            "/status/state_revision",
            json!(u64::MAX),
            "counter overflow",
        ),
        ("/tasks", json!([]), "missing first plan task"),
        (
            "/tasks/0/depends_on",
            json!(null),
            "missing task dependencies",
        ),
        ("/tasks/1/id", json!("a"), "duplicate task id"),
        ("/plan/path", json!(null), "missing or invalid path"),
    ] {
        refused("activate", edited(&request, pointer, value), expected);
    }
}

#[test]
fn every_transition_is_allowed_only_from_its_states() {
    const STATES: [&str; 8] = [
        "pending",
        "ready",
        "running",
        "awaiting_agent",
        "awaiting_approval",
        "succeeded",
        "failed",
        "blocked",
    ];
    let running = &STATES[2..5];
    let active = call("activate", activation()).unwrap();
    for (action, allowed) in [
        ("running", &STATES[..2]),
        ("awaiting_agent", &STATES[2..3]),
        ("awaiting_approval", &STATES[2..3]),
        ("failed", running),
        ("blocked", running),
        ("cancelled", running),
        ("ready", &STATES[6..]),
    ] {
        for from in STATES {
            let request = json!({
                "status": edited(&active, "/tasks/a/state", json!(from)), "plan_digest": "d",
                "task": {"id": "a", "phase": "DEFINE", "depends_on": []},
                "state": action, "detail": "x".repeat(600), "updated_at": "T2"
            });
            let result = call("transition", request);
            assert_eq!(
                result.is_ok(),
                allowed.contains(&from),
                "{from} -> {action}"
            );
            if let Ok(next) = result {
                assert_eq!(next["tasks"]["a"]["state"], action);
                assert_eq!(next["state_revision"], 2);
                if let Some(detail) = next["tasks"]["a"]["detail"].as_str() {
                    assert_eq!(detail.len(), 500);
                }
            }
        }
    }
    let start = json!({
        "status": active, "plan_digest": "d", "updated_at": "T2", "detail": "",
        "task": {"id": "b", "phase": "SCHEMAS", "depends_on": ["a"]}, "state": "running"
    });
    refused("transition", start.clone(), "dependencies not succeeded");
    for (pointer, value, expected) in [
        ("/plan_digest", json!("old"), "digest binding mismatch"),
        (
            "/status/plan_digest",
            json!("old"),
            "digest binding mismatch",
        ),
        ("/status/tasks", json!([]), "invalid task status"),
        ("/task/id", json!("z"), "no current state"),
        ("/state", json!("skipped"), "unsupported task transition"),
    ] {
        refused("transition", edited(&start, pointer, value), expected);
    }
}

#[test]
fn completion_is_recorded_once_and_moves_the_phase() {
    let mut active = call("activate", activation()).unwrap();
    active["tasks"]["a"]["state"] = json!("running");
    active["history"] = json!(vec![json!({"note": "old"}); 50]);
    let request = json!({
        "status": active, "task_id": "a", "run_id": "r1", "plan_id": "p", "plan_digest": "d",
        "output_digest": "o", "skill": "s", "updated_at": "T3", "tasks": activation()["tasks"]
    });
    let done = call("complete", request.clone()).unwrap();
    assert_eq!(done["phase"], "SCHEMAS");
    assert_eq!(done["advance"], 1);
    assert_eq!(done["task_receipts"]["a:r1"]["output_digest"], "o");
    assert_eq!(done["history"].as_array().unwrap().len(), 50);
    assert_eq!(done["history"][49]["task_id"], "a");
    let replay = edited(&request, "/status", done.clone());
    assert_eq!(call("complete", replay.clone()).unwrap(), done);
    refused(
        "complete",
        edited(&replay, "/run_id", json!("r2")),
        "cannot complete from",
    );
    for (pointer, value, expected) in [
        ("/task_id", json!("z"), "not in plan"),
        ("/tasks", json!(null), "missing task order"),
        ("/status/history", json!({}), "invalid status history"),
        ("/plan_digest", json!("x"), "digest binding mismatch"),
    ] {
        refused("complete", edited(&request, pointer, value), expected);
    }
}

#[test]
fn a_captured_change_replays_byte_for_byte_in_another_worktree() {
    let fixture = Fixture::new();
    let writer = fixture.worktree("writer");
    fs::write(writer.join("kept.txt"), "two\n").unwrap();
    fs::remove_file(writer.join("removed.txt")).unwrap();
    fs::create_dir(writer.join("dir")).unwrap();
    fs::write(writer.join("dir/ñandú binario"), b"\0\xff\n").unwrap();
    let files = json!(["dir/ñandú binario", "kept.txt", "removed.txt"]);
    assert_eq!(
        call("changed_files", json!({"root": writer})).unwrap(),
        files
    );
    let request = json!({
        "root": writer, "files": files, "task_id": "t", "temp_root": fixture.root,
        "base_revision": fixture.head
    });
    refused(
        "capture_patch",
        edited(&request, "/files", json!(["kept.txt"])),
        "approved write_scope",
    );
    refused(
        "capture_patch",
        edited(&request, "/task_id", json!("../t")),
        "invalid worktree name",
    );
    let captured = call("capture_patch", request).unwrap();
    let manifest = captured["manifest"].clone();
    assert_eq!(manifest["sha256"]["removed.txt"], "deleted");
    assert_eq!(manifest["sha256"]["kept.txt"], sha(b"two\n"));

    let target = fixture.worktree("target");
    let mut replay = fixture.request("target");
    replay["accepted"] = json!([{"patch": captured["path"], "manifest": manifest}]);
    replay["seal_task"] = json!("next");
    call("replay_accepted", replay.clone()).unwrap();
    call(
        "verify_staging",
        json!({"root": target, "manifest": manifest}),
    )
    .unwrap();
    assert_eq!(
        fs::read(target.join("dir/ñandú binario")).unwrap(),
        b"\0\xff\n"
    );
    assert!(git(&target, &["log", "-1", "--format=%s"]).contains("next"));
    // The sealed commit moved HEAD, so a second replay is not on the reviewed base.
    refused("replay_accepted", replay, "differs from the reviewed base");

    let patch = json!({
        "patch": captured["path"], "manifest": manifest, "base_revision": fixture.head
    });
    call("verify_patch", patch.clone()).unwrap();
    for (pointer, value, expected) in [
        ("/manifest/patch_sha256", json!("0"), "stale patch digest"),
        ("/manifest/patch_sha256", json!(""), "missing patch_sha256"),
        (
            "/base_revision",
            json!("other"),
            "stale manifest base_revision",
        ),
        ("/patch", json!(fixture.root), "stale or missing patch"),
    ] {
        refused("verify_patch", edited(&patch, pointer, value), expected);
    }
    let mut apply = patch;
    apply["root"] = json!(target);
    refused("apply_patch", apply, "git apply failed");
    for name in ["writer", "target"] {
        call("remove_worktree", fixture.request(name)).unwrap();
        assert!(!fixture.root.join(name).exists());
    }
}

#[test]
fn worktrees_stay_inside_their_temporary_root() {
    let fixture = Fixture::new();
    let request = fixture.request("writer");
    for name in ["", "..", "a/b", "/abs", "."] {
        refused(
            "create_worktree",
            edited(&request, "/name", json!(name)),
            "invalid worktree name",
        );
    }
    refused(
        "create_worktree",
        edited(&request, "/base_revision", json!("HEAD")),
        "invalid worktree base revision",
    );
    refused(
        "create_worktree",
        edited(&request, "/base_revision", json!("0".repeat(40))),
        "git worktree failed",
    );
    let link = fixture.root.with_file_name("link");
    symlink(&fixture.root, &link).unwrap();
    refused(
        "create_worktree",
        edited(&request, "/temp_root", json!(link)),
        "canonical real directory",
    );
    symlink(&fixture.repo, fixture.root.join("linked")).unwrap();
    refused(
        "remove_worktree",
        fixture.request("linked"),
        "linked worktree path rejected",
    );
    // A plain repository is never a replay target.
    let mut replay = request;
    replay["temp_root"] = json!(fixture.repo.parent().unwrap());
    replay["name"] = json!("repo");
    replay["accepted"] = json!([]);
    refused("replay_accepted", replay, "temporary linked worktree");
    assert_eq!(git(&fixture.repo, &["worktree", "list"]).lines().count(), 1);
}

#[test]
fn artifacts_are_regular_files_inside_the_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root");
    fs::create_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("dir/file"), "x").unwrap();
    symlink(root.join("dir"), root.join("alias")).unwrap();
    let request = |path: &str, digest: Value| json!({"root": root, "artifacts": [{"path": path, "sha256": digest}]});
    let record = json!([{"path": "dir/file", "sha256": sha(b"x"), "size": 1, "type": "file"}]);
    for digest in [json!(null), json!(""), json!(sha(b"x"))] {
        assert_eq!(
            call("artifact_records", request("dir/file", digest)).unwrap(),
            record
        );
    }
    let digest = call("artifact_digest", request("dir/file", json!(null))).unwrap();
    assert_eq!(digest.as_str().unwrap().len(), 64);
    for (path, expected) in [
        ("dir/file", "content mismatch"),
        ("dir/none", "evidence artifact missing"),
        ("dir", "not a regular file"),
        ("dir/file/x", "not a directory"),
        ("../root/dir/file", "invalid manifest path"),
        ("/etc/passwd", "invalid manifest path"),
        (".git/config", "invalid manifest path"),
        ("", "invalid manifest path"),
    ] {
        refused("artifact_records", request(path, json!("0")), expected);
    }
    assert!(call("artifact_records", request("alias/file", json!(null))).is_err());
    refused(
        "artifact_records",
        json!({"root": root}),
        "missing evidence artifacts",
    );
}

#[test]
fn staging_must_match_its_manifest_exactly() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a"), "x").unwrap();
    let request = json!({
        "root": temp.path(),
        "manifest": {"files": ["a", "gone"], "sha256": {"a": sha(b"x"), "gone": "deleted"}}
    });
    call("verify_staging", request.clone()).unwrap();
    for (pointer, value, expected) in [
        ("/manifest/files", json!(["a"]), "file list differs"),
        (
            "/manifest/files",
            json!(["a", "gone", "a"]),
            "file list differs",
        ),
        ("/manifest/files", json!([1]), "invalid manifest file"),
        ("/manifest/files", json!(null), "missing file list"),
        ("/manifest/sha256", json!(null), "missing sha256 mapping"),
        ("/manifest/sha256/a", json!("deleted"), "expected deleted"),
        (
            "/manifest/sha256/gone",
            json!("0"),
            "digest mismatch (missing)",
        ),
    ] {
        refused("verify_staging", edited(&request, pointer, value), expected);
    }
}

#[test]
fn completion_evidence_must_prove_its_own_operation() {
    let evidence = json!({
        "phase": "DEFINE", "operation_id": "specify", "skill": "plan-specification",
        "verifications": [{"kind": "spec_deliverable", "ok": true}]
    });
    call("validate_completion_evidence", evidence.clone()).unwrap();
    for (pointer, value, expected) in [
        ("/operation_id", json!("unknown"), "cannot complete phase"),
        ("/phase", json!("VALIDATE"), "cannot complete phase"),
        (
            "/skill",
            json!("role-back"),
            "does not match operation skill",
        ),
        ("/verifications", json!([]), "required and non-empty"),
        (
            "/verifications/0/ok",
            json!("true"),
            "missing required verifications",
        ),
    ] {
        refused(
            "validate_completion_evidence",
            edited(&evidence, pointer, value),
            expected,
        );
    }
}

#[test]
fn persist_needs_inherited_descriptors() {
    for (fields, expected) in [
        (json!({}), "missing state directory fd"),
        (json!({"directory_fd": 0}), "missing state directory fd"),
        (
            json!({"directory_fd": 9, "lock_fd": 1}),
            "missing status lock fd",
        ),
    ] {
        refused("persist_status", fields, expected);
    }
}
