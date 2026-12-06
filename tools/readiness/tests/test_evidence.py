"""Evidence parsers, finding schema, and secret redaction."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.evidence.normalize import (  # noqa: E402
    EvidenceError,
    load_cyclonedx,
    load_junit,
    load_sarif,
    make_finding,
    redact_secrets,
    validate_result,
)


FIXTURES = Path(__file__).parent / "fixtures"


def test_redact_secrets() -> None:
    raw = "token=ghp_abcdefghijklmnopqrstuv password=hunter2 sk-abcdefghijklmnopqrstuvwxyz"
    out = redact_secrets(raw)
    assert "ghp_" not in out
    assert "hunter2" not in out
    assert "sk-" not in out
    assert "[REDACTED]" in out


def test_junit_pass(tmp_path: Path) -> None:
    path = tmp_path / "junit.xml"
    path.write_text(
        '<?xml version="1.0"?><testsuite tests="2" failures="0" errors="0"></testsuite>',
        encoding="utf-8",
    )
    data = load_junit(path)
    assert data["passed"] is True


def test_junit_malformed(tmp_path: Path) -> None:
    path = tmp_path / "bad.xml"
    path.write_text("<not-junit>", encoding="utf-8")
    with pytest.raises(EvidenceError):
        load_junit(path)


def test_sarif_ok(tmp_path: Path) -> None:
    path = tmp_path / "out.sarif"
    path.write_text(json.dumps({"runs": [{"results": [{"ruleId": "x"}]}]}), encoding="utf-8")
    assert load_sarif(path)["result_count"] == 1


def test_sarif_malformed(tmp_path: Path) -> None:
    path = tmp_path / "bad.sarif"
    path.write_text("{}", encoding="utf-8")
    with pytest.raises(EvidenceError):
        load_sarif(path)


def test_cyclonedx_ok(tmp_path: Path) -> None:
    path = tmp_path / "bom.json"
    path.write_text(
        json.dumps({"bomFormat": "CycloneDX", "components": [{"name": "a"}]}),
        encoding="utf-8",
    )
    assert load_cyclonedx(path)["component_count"] == 1


def test_finding_hypothesis_vs_demonstrated() -> None:
    demo = make_finding(
        criterion_id="TEST-UNIT-001",
        severity="R0",
        status="FAIL",
        kind="demonstrated",
        summary="suite failed",
    )
    hyp = make_finding(
        criterion_id="TEST-UNIT-001",
        severity="R2",
        status="UNKNOWN",
        kind="hypothesis",
        summary="maybe flaky; need evidence",
    )
    assert demo["kind"] == "demonstrated"
    assert hyp["kind"] == "hypothesis"


def test_finding_redacts_summary() -> None:
    doc = make_finding(
        criterion_id="SEC-PRACTICE-001",
        severity="R0",
        status="FAIL",
        kind="demonstrated",
        summary="leaked ghp_abcdefghijklmnopqrstuvwxyz12",
    )
    assert "ghp_" not in doc["summary"]


def test_result_schema() -> None:
    validate_result(
        {
            "schema_version": 1,
            "repository": "Soluciones-Alexendros/machineroom",
            "commit_sha": "abcd1234",
            "policy_digest": "sha256:" + ("a" * 64),
            "criterion_id": "CI-GATE-001",
            "status": "UNKNOWN",
            "tool": {"name": None, "version": None},
            "observed_at": None,
            "artifact_digest": None,
            "evidence": [],
            "reason": "not run",
        }
    )
