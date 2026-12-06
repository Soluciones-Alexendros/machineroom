"""Golden fixtures for the deterministic readiness evaluator."""

from __future__ import annotations

import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.catalog import load_catalog  # noqa: E402
from readiness.evaluation.engine import (  # noqa: E402
    CriterionEvidence,
    evaluate,
)


COMMIT = "abc1234deadbeef"


def test_d_zero_invalid() -> None:
    catalog = load_catalog()
    # linux-arch only + P0 maturity → DIST-ARCH required_for P1/P2 → empty set
    result = evaluate(
        catalog,
        validation_profiles=["linux-arch"],
        maturity="P0",
        expected_commit=COMMIT,
        evidence_by_criterion={},
    )
    assert result.valid is False
    assert "D=0" in result.reason


def test_na_requires_rule_and_justification() -> None:
    catalog = load_catalog()
    result = evaluate(
        catalog,
        validation_profiles=["common"],
        maturity="P1",
        expected_commit=COMMIT,
        evidence_by_criterion={
            "REPO-STRUCT-001": [
                CriterionEvidence(status="N/A", reason="skip"),
            ],
            "CI-GATE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "SEC-PRACTICE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
        },
    )
    assert result.by_criterion["REPO-STRUCT-001"]["status"] == "ERROR"


def test_na_justified() -> None:
    catalog = load_catalog()
    result = evaluate(
        catalog,
        validation_profiles=["common"],
        maturity="P1",
        expected_commit=COMMIT,
        evidence_by_criterion={
            "REPO-STRUCT-001": [
                CriterionEvidence(
                    status="N/A",
                    na_rule="docs-only-repo",
                    na_justification="no product tree",
                    reason="docs only",
                )
            ],
            "CI-GATE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "SEC-PRACTICE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
        },
    )
    assert result.valid is True
    assert result.by_criterion["REPO-STRUCT-001"]["status"] == "N/A"
    assert result.scores["R"] == 100.0


def test_foreign_commit_sha() -> None:
    catalog = load_catalog()
    result = evaluate(
        catalog,
        validation_profiles=["common"],
        maturity="P0",
        expected_commit=COMMIT,
        evidence_by_criterion={
            "REPO-STRUCT-001": [
                CriterionEvidence(status="PASS", commit_sha="other"),
            ],
            "CI-GATE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
        },
    )
    assert result.by_criterion["REPO-STRUCT-001"]["status"] == "ERROR"


def test_expiration_unknown() -> None:
    catalog = load_catalog()
    now = datetime(2026, 12, 6, tzinfo=timezone.utc)
    result = evaluate(
        catalog,
        validation_profiles=["common"],
        maturity="P1",
        expected_commit=COMMIT,
        now=now,
        evidence_by_criterion={
            "REPO-STRUCT-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "CI-GATE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "SEC-PRACTICE-001": [
                CriterionEvidence(
                    status="PASS",
                    commit_sha=COMMIT,
                    expires_at=now - timedelta(hours=1),
                )
            ],
        },
    )
    assert result.by_criterion["SEC-PRACTICE-001"]["status"] == "UNKNOWN"


def test_tool_error() -> None:
    catalog = load_catalog()
    result = evaluate(
        catalog,
        validation_profiles=["python"],
        maturity="P1",
        expected_commit=COMMIT,
        evidence_by_criterion={
            "TEST-UNIT-001": [
                CriterionEvidence(status="PASS", tool_error=True, reason="timeout")
            ],
            "TEST-COV-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
        },
    )
    assert result.by_criterion["TEST-UNIT-001"]["status"] == "ERROR"


def test_multi_evidence_fail_wins() -> None:
    catalog = load_catalog()
    result = evaluate(
        catalog,
        validation_profiles=["python"],
        maturity="P1",
        expected_commit=COMMIT,
        evidence_by_criterion={
            "TEST-UNIT-001": [
                CriterionEvidence(status="PASS", commit_sha=COMMIT),
                CriterionEvidence(status="FAIL", commit_sha=COMMIT, reason="suite b"),
            ],
            "TEST-COV-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
        },
    )
    assert result.by_criterion["TEST-UNIT-001"]["status"] == "FAIL"


def test_profile_duplication_stable_scores() -> None:
    catalog = load_catalog()
    a = evaluate(
        catalog,
        validation_profiles=["common", "release"],
        maturity="P1",
        expected_commit=COMMIT,
        evidence_by_criterion={
            "REPO-STRUCT-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "CI-GATE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "SEC-PRACTICE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
        },
    )
    b = evaluate(
        catalog,
        validation_profiles=["common"],
        maturity="P1",
        expected_commit=COMMIT,
        evidence_by_criterion={
            "REPO-STRUCT-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "CI-GATE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
            "SEC-PRACTICE-001": [CriterionEvidence(status="PASS", commit_sha=COMMIT)],
        },
    )
    assert a.scores["D"] == b.scores["D"]
    assert a.scores["R"] == b.scores["R"] == 100.0
