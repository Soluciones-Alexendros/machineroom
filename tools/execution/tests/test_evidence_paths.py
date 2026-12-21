"""Evidencia: ramas de rechazo de manifiesto, artefactos, run_id y carga estricta."""

from __future__ import annotations

import json
import os
import re
import sys
import uuid
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

import plan_runtime  # noqa: E402
from execution import evidence  # noqa: E402
from execution.ops import OpResult  # noqa: E402

DIG = "c" * 64
VERIFIED = [{"kind": "integrate_result", "ok": True}]


def result(outcome: str = "succeeded", **overrides: Any) -> OpResult:
    fields: dict[str, Any] = {
        "operation_id": "integrate",
        "outcome": outcome,
        "returncode": 0,
        "duration_ms": 1,
        "detail": "",
        "effect": "write-workspace",
        "run_id": str(uuid.uuid4()),
        "plan_digest": DIG,
    }
    fields.update(overrides)
    return OpResult(**fields)


def store(repo: Path, *, res: OpResult | None = None, **kwargs: Any) -> str:
    (repo / "out.txt").write_text("deliverable", encoding="utf-8")
    params: dict[str, Any] = {
        "artifacts": ["out.txt"],
        "phase": "INTEGRATE",
        "skill": "project-status",
        "target": "repo",
        "verifications": VERIFIED,
    }
    params.update(kwargs)
    return evidence.store_result(repo, res or result(), **params)


def evidence_file(repo: Path, run_id: str) -> Path:
    return evidence.evidence_dir(repo) / f"{run_id}.json"


def rewrite(repo: Path, run_id: str, **changes: Any) -> None:
    path = evidence_file(repo, run_id)
    data = json.loads(path.read_text(encoding="utf-8"))
    data.update(changes)
    path.write_text(json.dumps(data), encoding="utf-8")


# --- content manifest ---


def test_manifest_of_missing_root_is_empty_digest(tmp_path: Path) -> None:
    manifest = evidence.content_manifest(tmp_path / "absent")

    assert manifest["entries"] == {}
    assert manifest["digest"] == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"


def test_manifest_records_symlinks_without_following_and_marks_escapes(tmp_path: Path) -> None:
    (tmp_path / "real").mkdir()
    (tmp_path / "real/f.txt").write_text("x", encoding="utf-8")
    (tmp_path / "inside").symlink_to("real")
    (tmp_path / "outside").symlink_to("/etc")
    (tmp_path / "link.txt").symlink_to("real/f.txt")

    entries = evidence.content_manifest(tmp_path)["entries"]

    assert entries["inside"].startswith("symlink:")
    assert entries["outside"].startswith("symlink-escape:")
    assert entries["link.txt"].startswith("symlink:")
    assert entries["real/f.txt"].startswith("file:")
    assert not any(key.startswith("inside/") for key in entries)


def test_manifest_records_special_nodes(tmp_path: Path) -> None:
    os.mkfifo(tmp_path / "pipe")

    assert evidence.content_manifest(tmp_path)["entries"]["pipe"].startswith("special:")


def test_manifest_skips_excluded_directories(tmp_path: Path) -> None:
    for name in ("node_modules", ".venv-local", "src"):
        (tmp_path / name).mkdir()
        (tmp_path / name / "f.txt").write_text(name, encoding="utf-8")

    assert set(evidence.content_manifest(tmp_path)["entries"]) == {"src/f.txt"}


@pytest.mark.skipif(os.geteuid() == 0, reason="root reads files without permission")
def test_manifest_fails_on_unreadable_file(tmp_path: Path) -> None:
    secret = tmp_path / "secret.txt"
    secret.write_text("x", encoding="utf-8")
    secret.chmod(0)
    try:
        with pytest.raises(ValueError, match=re.escape("unreadable file secret.txt")):
            evidence.content_manifest(tmp_path)
    finally:
        secret.chmod(0o600)


# --- artifacts ---


def test_artifacts_digest_requires_artifacts(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="artifacts required"):
        evidence.artifacts_digest(tmp_path, [])


@pytest.mark.parametrize("path", ["", "../escape.txt", "a/../b.txt"])
def test_invalid_artifact_paths_are_rejected(tmp_path: Path, path: str) -> None:
    with pytest.raises(ValueError, match="invalid artifact path"):
        evidence.artifacts_digest(tmp_path, [path])
    with pytest.raises(ValueError, match="invalid artifact path"):
        evidence._declared_artifacts(tmp_path, [path])


def test_artifact_leaf_symlink_is_rejected(tmp_path: Path) -> None:
    (tmp_path / "real.txt").write_text("x", encoding="utf-8")
    (tmp_path / "link.txt").symlink_to("real.txt")

    with pytest.raises(ValueError, match=re.escape("artifact symlink rejected: link.txt")):
        evidence.artifacts_digest(tmp_path, ["link.txt"])


def test_artifact_symlink_ancestor_inside_root_is_rejected(tmp_path: Path) -> None:
    (tmp_path / "real").mkdir()
    (tmp_path / "real/f.txt").write_text("x", encoding="utf-8")
    (tmp_path / "alias").symlink_to("real")

    with pytest.raises(ValueError, match="artifact symlink rejected"):
        evidence.artifacts_digest(tmp_path, ["alias/f.txt"])


def test_artifact_symlink_ancestor_escaping_root_is_rejected(tmp_path: Path) -> None:
    outside = tmp_path / "outside"
    repo = tmp_path / "repo"
    outside.mkdir()
    repo.mkdir()
    (outside / "f.txt").write_text("x", encoding="utf-8")
    (repo / "escape").symlink_to(outside)

    with pytest.raises(ValueError, match="artifact symlink ancestor escapes"):
        evidence.artifacts_digest(repo, ["escape/f.txt"])


def test_absolute_artifact_outside_root_is_rejected(tmp_path: Path) -> None:
    repo = tmp_path / "repo"
    repo.mkdir()
    (tmp_path / "f.txt").write_text("x", encoding="utf-8")

    with pytest.raises(ValueError, match="artifact outside repo root"):
        evidence.artifacts_digest(repo, [str(tmp_path / "f.txt")])


def test_missing_artifact_and_hash_mismatch(tmp_path: Path) -> None:
    (tmp_path / "f.txt").write_text("x", encoding="utf-8")

    with pytest.raises(ValueError, match=re.escape("evidence artifact missing: nope.txt")):
        evidence.artifacts_digest(tmp_path, ["nope.txt"])
    with pytest.raises(ValueError, match=re.escape("artifact content mismatch: f.txt")):
        evidence.artifacts_digest(tmp_path, [{"path": "f.txt", "sha256": "0" * 64}])


def test_declared_artifacts_normalizes_absolute_paths(tmp_path: Path) -> None:
    root = tmp_path.resolve()

    declared = evidence._declared_artifacts(root, [str(root / "a/b.txt"), {"path": "c.txt", "sha256": DIG}])

    assert declared == [{"path": "a/b.txt", "sha256": None}, {"path": "c.txt", "sha256": DIG}]


def test_artifacts_go_through_the_rust_worker_when_enabled(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    calls: list[tuple[str, dict[str, Any]]] = []

    def fake_call(operation: str, **fields: Any) -> Any:
        calls.append((operation, fields))
        return "digest-from-worker" if operation == "artifact_digest" else [{"path": "a.txt"}]

    monkeypatch.setattr(plan_runtime, "enabled", lambda: True)
    monkeypatch.setattr(plan_runtime, "call", fake_call)

    assert evidence.artifacts_digest(tmp_path, ["a.txt"]) == "digest-from-worker"
    assert evidence._artifact_records(tmp_path, ["a.txt"]) == [{"path": "a.txt"}]
    assert [name for name, _ in calls] == ["artifact_digest", "artifact_records"]
    assert calls[0][1]["artifacts"] == [{"path": "a.txt", "sha256": None}]


# --- run ids and store ---


@pytest.mark.parametrize("run_id", ["", "not-a-uuid", "../" + str(uuid.uuid4())])
def test_run_id_must_be_a_bare_uuid(run_id: str) -> None:
    with pytest.raises(ValueError, match="run_id must be a UUID"):
        evidence._validate_run_id(run_id)


def test_new_run_id_is_a_valid_uuid() -> None:
    run_id = evidence.new_run_id()

    assert evidence._validate_run_id(run_id) == run_id


def test_store_generates_run_id_when_absent(tmp_path: Path) -> None:
    run_id = store(tmp_path, res=result(run_id=""))

    assert evidence_file(tmp_path, run_id).is_file()


@pytest.mark.parametrize("outcome", ["simulated", "awaiting_agent", "awaiting_approval", "blocked"])
def test_store_rejects_non_terminal_outcomes(tmp_path: Path, outcome: str) -> None:
    with pytest.raises(ValueError, match="non-terminal outcome"):
        store(tmp_path, res=result(outcome))


@pytest.mark.parametrize("outcome", ["not_run", "weird"])
def test_store_rejects_unknown_outcome(tmp_path: Path, outcome: str) -> None:
    with pytest.raises(ValueError, match=f"unsupported outcome for evidence: {outcome}"):
        store(tmp_path, res=result(outcome))


def test_store_keeps_failed_runs_without_bindings(tmp_path: Path) -> None:
    run_id = evidence.store_result(tmp_path, result("failed", returncode=1, detail="password=hunter2 boom"))

    data = json.loads(evidence_file(tmp_path, run_id).read_text(encoding="utf-8"))
    assert data["outcome"] == "failed"
    assert data["detail"] == "[REDACTED] boom"
    assert data["output_digest"] == evidence.work_digest(tmp_path)


@pytest.mark.parametrize(
    ("overrides", "message"),
    [
        ({"returncode": 2}, "succeeded requires returncode 0 or None"),
        ({"detail": "ACTION_FAILED: x"}, "succeeded rejects failed action detail"),
        ({"plan_digest": " "}, "succeeded requires plan_digest"),
    ],
)
def test_store_rejects_inconsistent_success(tmp_path: Path, overrides: dict[str, Any], message: str) -> None:
    with pytest.raises(ValueError, match=message):
        store(tmp_path, res=result(**overrides))


@pytest.mark.parametrize("field", ["phase", "skill", "target"])
def test_store_rejects_success_without_binding(tmp_path: Path, field: str) -> None:
    with pytest.raises(ValueError, match=f"succeeded requires {field}"):
        blank: dict[str, Any] = {field: ""}
        store(tmp_path, **blank)


def test_store_rejects_run_id_collision(tmp_path: Path) -> None:
    run_id = str(uuid.uuid4())
    store(tmp_path, res=result(run_id=run_id))

    with pytest.raises(ValueError, match="evidence collision"):
        store(tmp_path, res=result(run_id=run_id))


def test_store_honours_explicit_digests_for_workspace_evidence(tmp_path: Path) -> None:
    run_id = evidence.store_result(
        tmp_path,
        result(),
        phase="INTEGRATE",
        skill="project-status",
        target="repo",
        input_digest="a" * 64,
        output_digest="b" * 64,
    )

    data = json.loads(evidence_file(tmp_path, run_id).read_text(encoding="utf-8"))
    assert (data["input_digest"], data["output_digest"]) == ("a" * 64, "b" * 64)


def test_store_for_complete_requires_artifacts_and_matching_skill(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="evidence artifacts required and non-empty for complete"):
        store(tmp_path, artifacts=None, require_complete_fields=True)
    with pytest.raises(ValueError, match="does not match operation skill"):
        store(tmp_path, skill="role-back", require_complete_fields=True)
    with pytest.raises(ValueError, match="verifications required"):
        store(tmp_path, verifications=[], require_complete_fields=True)
    with pytest.raises(ValueError, match=r"missing required verifications: \['integrate_result'\]"):
        store(tmp_path, verifications=[{"kind": "integrate_result", "ok": False}], require_complete_fields=True)


def test_store_for_complete_rejects_operation_outside_phase(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="cannot complete phase STATUS"):
        store(tmp_path, phase="STATUS", require_complete_fields=True)
    with pytest.raises(ValueError, match="'ghost' cannot complete phase INTEGRATE"):
        store(tmp_path, res=result(operation_id="ghost"), require_complete_fields=True)


def test_completion_requirements_delegate_to_rust_worker(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    seen: list[str] = []
    monkeypatch.setattr(plan_runtime, "enabled", lambda: True)
    monkeypatch.setattr(plan_runtime, "call", lambda operation, **_: seen.append(operation))

    evidence._validate_completion_requirements({"phase": "INTEGRATE", "operation_id": "ghost"})

    assert seen == ["validate_completion_evidence"]


# --- load ---


def test_load_round_trip_with_every_expectation(tmp_path: Path) -> None:
    run_id = store(tmp_path, require_complete_fields=True)

    data = evidence.load_evidence(
        tmp_path,
        run_id,
        expected_phase="INTEGRATE",
        expected_skill="project-status",
        expected_target="repo",
        expected_operation="integrate",
    )

    assert data["run_id"] == run_id


def test_load_detects_stale_artifact(tmp_path: Path) -> None:
    run_id = store(tmp_path)
    (tmp_path / "out.txt").write_text("changed", encoding="utf-8")

    with pytest.raises(ValueError, match=re.escape("artifact content mismatch: out.txt")):
        evidence.load_evidence(tmp_path, run_id)


def test_load_detects_stale_workspace_digest(tmp_path: Path) -> None:
    run_id = evidence.store_result(tmp_path, result(), phase="INTEGRATE", skill="project-status", target="repo")
    (tmp_path / "new.txt").write_text("drift", encoding="utf-8")

    with pytest.raises(ValueError, match="evidence stale: workspace content digest changed"):
        evidence.load_evidence(tmp_path, run_id)
    assert evidence.load_evidence(tmp_path, run_id, revalidate_content=False)["run_id"] == run_id


@pytest.mark.parametrize(
    ("kwargs", "message"),
    [
        ({"expected_skill": "role-back"}, "evidence skill mismatch: project-status != role-back"),
        ({"expected_target": "other"}, "evidence target mismatch: repo != other"),
        ({"expected_operation": "status"}, "evidence operation mismatch: integrate != status"),
        ({"expected_phase": "STATUS"}, "evidence phase mismatch: INTEGRATE != STATUS"),
    ],
)
def test_load_rejects_mismatched_bindings(tmp_path: Path, kwargs: dict[str, Any], message: str) -> None:
    run_id = store(tmp_path)

    with pytest.raises(ValueError, match=message):
        evidence.load_evidence(tmp_path, run_id, **kwargs)


def test_load_rejects_missing_and_symlinked_files(tmp_path: Path) -> None:
    run_id = store(tmp_path)
    other = str(uuid.uuid4())

    with pytest.raises(FileNotFoundError, match="evidence missing"):
        evidence.load_evidence(tmp_path, other)

    target = evidence_file(tmp_path, run_id)
    evidence_file(tmp_path, other).symlink_to(target)
    with pytest.raises(ValueError, match="evidence file symlink rejected"):
        evidence.load_evidence(tmp_path, other)


def test_load_rejects_symlinked_store(tmp_path: Path) -> None:
    repo = tmp_path / "repo"
    store_dir = evidence.evidence_dir(repo)
    store_dir.parent.mkdir(parents=True)
    (tmp_path / "elsewhere").mkdir()
    store_dir.symlink_to(tmp_path / "elsewhere")

    with pytest.raises(ValueError, match="evidence store symlink rejected"):
        evidence.load_evidence(repo, str(uuid.uuid4()))
    with pytest.raises(ValueError, match="evidence store must not be a symlink"):
        store(repo)


@pytest.mark.parametrize(
    ("changes", "message"),
    [
        ({"outcome": "blocked"}, "evidence outcome is non-terminal"),
        ({"outcome": "failed"}, "evidence outcome not success: failed"),
        ({"schema_version": 2}, "evidence schema_version must be 1"),
        ({"target": ""}, "evidence missing required field: target"),
        ({"target": 7}, "evidence field target must be string, got int"),
        ({"plan_digest": "xyz"}, "evidence plan_digest must be sha256 hex"),
        ({"artifacts": "out.txt"}, "evidence artifacts must be a list"),
        ({"output_digest": ""}, "evidence missing required field: output_digest"),
    ],
)
def test_load_rejects_tampered_payloads(tmp_path: Path, changes: dict[str, Any], message: str) -> None:
    run_id = store(tmp_path)
    rewrite(tmp_path, run_id, **changes)

    with pytest.raises(ValueError, match=message):
        evidence.load_evidence(tmp_path, run_id)


def test_check_phase_and_expected_field_report_missing_values() -> None:
    with pytest.raises(ValueError, match="evidence missing phase"):
        evidence._check_phase_operation({"phase": ""}, "INTEGRATE")
    with pytest.raises(ValueError, match="evidence missing operation_id"):
        evidence._check_phase_operation({"phase": "INTEGRATE"}, "INTEGRATE")
    with pytest.raises(ValueError, match="custom missing"):
        evidence._check_expected_field({}, "skill", "x", missing="custom missing", label="skill")


def test_output_digest_check_uses_paths_of_dict_artifacts(tmp_path: Path) -> None:
    (tmp_path / "a.txt").write_text("a", encoding="utf-8")
    digest = evidence.artifacts_digest(tmp_path, ["a.txt"])

    evidence._check_output_digest(tmp_path, {"output_digest": digest, "artifacts": [{"path": "a.txt"}, {"path": ""}]})
    with pytest.raises(ValueError, match="evidence missing output_digest"):
        evidence._check_output_digest(tmp_path, {"artifacts": []})


def test_output_digest_check_delegates_to_worker_when_enabled(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(plan_runtime, "enabled", lambda: True)
    monkeypatch.setattr(plan_runtime, "call", lambda operation, **_: "w" * 64)

    evidence._check_output_digest(tmp_path, {"output_digest": "w" * 64, "artifacts": ["a.txt"]})
    with pytest.raises(ValueError, match="evidence stale: artifact content digest changed"):
        evidence._check_output_digest(tmp_path, {"output_digest": "x" * 64, "artifacts": ["a.txt"]})


def test_redact_truncates_and_handles_empty() -> None:
    assert evidence._redact("") == ""
    assert evidence._redact("token: abc api_key=1 secret 2 passwd:3") == "[REDACTED] [REDACTED] [REDACTED] [REDACTED]"
    assert len(evidence._redact("x" * 5000)) == 2000
