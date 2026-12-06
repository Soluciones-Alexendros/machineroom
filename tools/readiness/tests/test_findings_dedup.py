"""Fixture-driven tests for finding fingerprint reuse and deduplication."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any, cast

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.evidence.normalize import fingerprint, make_finding, validate_finding  # noqa: E402
from readiness.findings.dedup import (  # noqa: E402
    dedup_key,
    deduplicate_findings,
    ensure_fingerprint,
    link_finding,
    normalize_location,
)

FIXTURES = Path(__file__).parent / "fixtures" / "findings_dedup.json"


def _load() -> dict[str, Any]:
    data = json.loads(FIXTURES.read_text(encoding="utf-8"))
    return cast(dict[str, Any], data)


def test_normalize_location() -> None:
    assert normalize_location("./src\\\\lib/foo.py") == "src/lib/foo.py"
    assert normalize_location("a//b/") == "a/b"
    assert normalize_location(None) == ""


def test_ensure_fingerprint_reuses_normalize() -> None:
    doc = make_finding(
        criterion_id="TEST-UNIT-001",
        severity="R0",
        status="FAIL",
        kind="demonstrated",
        summary="suite failed",
        location="src/x.py",
    )
    assert ensure_fingerprint(doc) == doc["fingerprint"]
    expected = fingerprint("TEST-UNIT-001", "R0", "FAIL", "src/x.py", "suite failed")
    assert doc["fingerprint"] == expected


def test_ensure_fingerprint_computes_when_missing() -> None:
    raw = {
        "criterion_id": "TEST-UNIT-001",
        "severity": "R0",
        "status": "FAIL",
        "summary": "suite failed",
        "location": "src/x.py",
    }
    assert ensure_fingerprint(raw) == fingerprint("TEST-UNIT-001", "R0", "FAIL", "src/x.py", "suite failed")


def test_link_finding_binds_criterion_evidence_location() -> None:
    linked = link_finding(
        {"summary": "need evidence", "severity": "R1", "status": "UNKNOWN", "kind": "hypothesis"},
        criterion_id="CI-GATE-001",
        evidence_ids=["ev-9"],
        location="./.github/workflows/ci.yml",
    )
    validate_finding(linked)
    assert linked["criterion_id"] == "CI-GATE-001"
    assert linked["evidence_ids"] == ["ev-9"]
    assert linked["location"] == ".github/workflows/ci.yml"


def test_dedup_merges_same_cause_preserves_evidence() -> None:
    data = _load()["duplicates_same_cause"]
    assert dedup_key(data[0]) == dedup_key(data[1])
    out = deduplicate_findings(data)
    assert len(out) == 1
    validate_finding(out[0])
    assert out[0]["kind"] == "demonstrated"
    assert out[0]["evidence_ids"] == ["ev-a", "ev-b"]
    assert out[0]["location"] == "src/lib/foo.py"


def test_distinct_cve_aliases_do_not_merge() -> None:
    data = _load()["distinct_cve_aliases"]
    assert dedup_key(data[0]) != dedup_key(data[1])
    out = deduplicate_findings(data)
    assert len(out) == 2
    for item in out:
        validate_finding(item)


def test_status_merge_picks_worst() -> None:
    data = _load()["status_merge"]
    out = deduplicate_findings(data)
    assert len(out) == 1
    assert out[0]["status"] == "FAIL"
    assert out[0]["kind"] == "demonstrated"
    assert out[0]["evidence_ids"] == ["e1", "e2"]


def test_dedup_stable_order_by_first_seen() -> None:
    a = {
        "criterion_id": "A",
        "severity": "R2",
        "status": "FAIL",
        "kind": "demonstrated",
        "summary": "first",
        "location": "a",
        "evidence_ids": ["1"],
    }
    b = {
        "criterion_id": "B",
        "severity": "R2",
        "status": "FAIL",
        "kind": "demonstrated",
        "summary": "second",
        "location": "b",
        "evidence_ids": ["2"],
    }
    out = deduplicate_findings([a, b, {**a, "evidence_ids": ["3"]}])
    assert [x["criterion_id"] for x in out] == ["A", "B"]
    assert out[0]["evidence_ids"] == ["1", "3"]
