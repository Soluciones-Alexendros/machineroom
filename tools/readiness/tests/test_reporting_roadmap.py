"""F4.3-F4.5: consumers, dry-run proposals, report/roadmap, fixture cycle."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any, cast

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

from readiness.cli import main  # noqa: E402
from readiness.evidence.normalize import make_finding, validate_finding  # noqa: E402
from readiness.findings.dedup import ensure_fingerprint  # noqa: E402
from readiness.reporting.consumers import (  # noqa: E402
    ConsumerError,
    assert_verdicts_unchanged,
    integrate_consumer_output,
    validate_consumer_findings,
)
from readiness.reporting.cycle import run_detect_plan_revalidate_cycle  # noqa: E402
from readiness.reporting.proposals import make_issue_proposal, upsert_proposals, validate_issue_proposal  # noqa: E402
from readiness.reporting.roadmap import generate_roadmap_bundle  # noqa: E402

FIXTURES = Path(__file__).parent / "fixtures" / "roadmap_cycle.json"


def _load() -> dict[str, Any]:
    return cast(dict[str, Any], json.loads(FIXTURES.read_text(encoding="utf-8")))


def _deps_by_fingerprint(findings: list[dict[str, Any]], by_criterion: dict[str, list[str]]) -> dict[str, list[str]]:
    """Map criterion dependency names to fingerprint edges for the fixture set."""
    fp_by_crit = {str(f["criterion_id"]): ensure_fingerprint(f) for f in findings}
    out: dict[str, list[str]] = {}
    for crit, deps in by_criterion.items():
        src = fp_by_crit[crit]
        out[src] = [fp_by_crit[d] for d in deps]
    return out


def test_issue_proposal_always_dry_run_no_github() -> None:
    finding = make_finding(
        criterion_id="TEST-UNIT-001",
        severity="R0",
        status="FAIL",
        kind="demonstrated",
        summary="suite failed",
        location="src/x.py",
        proposal="fix tests",
        acceptance_test="pytest exits 0",
    )
    prop = make_issue_proposal(finding, evidence_sha="abc1234")
    validate_issue_proposal(prop)
    assert prop["dry_run"] is True
    assert prop["github_issue"] is None
    assert prop["fingerprint"] == finding["fingerprint"]
    assert "fix tests" in (prop["solution"] or "")


def test_upsert_proposals_idempotent_by_fingerprint() -> None:
    finding = make_finding(
        criterion_id="A",
        severity="R1",
        status="FAIL",
        kind="demonstrated",
        summary="gap",
        location="a",
    )
    first = make_issue_proposal(finding)
    second = make_issue_proposal(finding)
    second["title"] = "[R1] A: updated title for same fingerprint"
    merged = upsert_proposals([first], [second])
    assert len(merged) == 1
    assert merged[0]["title"].startswith("[R1]")
    assert merged[0]["dry_run"] is True


def test_consumer_validates_schema_and_allowed_ids() -> None:
    raw = [
        {
            "criterion_id": "TEST-UNIT-001",
            "severity": "R0",
            "status": "FAIL",
            "kind": "hypothesis",
            "summary": "IA suspects flake",
            "evidence_ids": ["ai-1"],
        }
    ]
    out = validate_consumer_findings(raw, consumer_id="project-definition-of-done")
    assert len(out) == 1
    validate_finding(out[0])
    assert out[0]["kind"] == "hypothesis"

    with pytest.raises(ConsumerError, match="unsupported consumer"):
        validate_consumer_findings(raw, consumer_id="random-agent")


def test_consumer_refuses_verdict_mutation() -> None:
    evaluation = {
        "TEST-UNIT-001": {"status": "FAIL", "weight": 1.0, "blocking": True},
        "CI-GATE-001": {"status": "PASS", "weight": 1.0, "blocking": False},
    }
    findings = [
        {
            "criterion_id": "TEST-UNIT-001",
            "severity": "R0",
            "status": "FAIL",
            "kind": "demonstrated",
            "summary": "still failing",
            "evidence_ids": ["e1"],
        }
    ]
    bundle = integrate_consumer_output(
        consumer_id="plan-agentic-loop",
        findings=findings,
        evaluation_by_criterion=evaluation,
    )
    assert bundle.evaluation_by_criterion["TEST-UNIT-001"]["status"] == "FAIL"
    # Mutating the returned copy must not affect caller when using integrate checks:
    mutated = {
        "TEST-UNIT-001": {"status": "PASS", "weight": 1.0, "blocking": True},
        "CI-GATE-001": {"status": "PASS", "weight": 1.0, "blocking": False},
    }
    with pytest.raises(ConsumerError, match="must not mutate verdict"):
        integrate_consumer_output(
            consumer_id="plan-agentic-loop",
            findings=findings,
            evaluation_by_criterion=evaluation,
            mutated_evaluation=mutated,
        )
    with pytest.raises(ConsumerError, match="must not mutate verdict"):
        assert_verdicts_unchanged(evaluation, mutated)


def _findings_from_fixture(rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    return [
        make_finding(
            criterion_id=raw["criterion_id"],
            severity=raw["severity"],
            status=raw["status"],
            kind=raw["kind"],
            summary=raw["summary"],
            location=raw.get("location"),
            evidence_ids=list(raw.get("evidence_ids") or []),
            proposal=raw.get("proposal"),
            acceptance_test=raw.get("acceptance_test"),
        )
        for raw in rows
    ]


def test_generate_roadmap_bundle_orders_and_renders() -> None:
    data = _load()
    findings = _findings_from_fixture(data["initial_findings"])
    deps = _deps_by_fingerprint(findings, data["deps"]["by_criterion"])
    readiness = {
        "valid": True,
        "policy_digest": "sha256:" + ("a" * 64),
        "maturity": "P1",
        "scores": {"R": 40.0, "E": 60.0},
        "blocking_failures": 1,
        "pending": 3,
        "by_criterion": {
            "TEST-UNIT-001": {"status": "FAIL", "weight": 1, "blocking": True, "reason": "unit suite failed"},
            "CI-GATE-001": {"status": "UNKNOWN", "weight": 1, "blocking": False, "reason": "ci gate evidence missing"},
            "SEC-SCA-001": {"status": "FAIL", "weight": 1, "blocking": False, "reason": "vulnerable dependency"},
        },
        "commit_sha": "deadbeef",
    }
    bundle = generate_roadmap_bundle(
        findings=findings,
        readiness=readiness,
        deps=deps,
        commit_sha="deadbeef",
    )
    assert bundle.ordered_ids[0] == ensure_fingerprint(findings[0])  # R0 first / dependency root
    assert all(p["dry_run"] is True and p["github_issue"] is None for p in bundle.proposals)
    assert "Corrective roadmap" in bundle.roadmap_md
    assert "Readiness report" in bundle.report_md
    assert bundle.roadmap["dry_run"] is True
    assert bundle.report["finding_count"] == 3


def test_cycle_closes_on_revalidation_pass() -> None:
    data = _load()
    initial = _findings_from_fixture(data["initial_findings"])
    reval_pass = _findings_from_fixture(data["revalidation_all_pass"])
    result = run_detect_plan_revalidate_cycle(initial, reval_pass, commit_sha="cafebabe")
    assert result.all_closed
    assert len(result.closed_fingerprints) == 3
    assert result.open_fingerprints == []
    assert result.bundle.roadmap["dry_run"] is True

    reval_partial = _findings_from_fixture(data["revalidation_partial"])
    partial = run_detect_plan_revalidate_cycle(initial, reval_partial, commit_sha="cafebabe")
    assert not partial.all_closed
    assert len(partial.closed_fingerprints) == 1
    assert len(partial.open_fingerprints) == 2


def test_cli_roadmap_dry_run_writes_artifacts(tmp_path: Path) -> None:
    repo = tmp_path / "repo"
    repo.mkdir()
    (repo / "README.md").write_text("# demo\n", encoding="utf-8")
    evidence = tmp_path / "evidence"
    evidence.mkdir()
    finding = make_finding(
        criterion_id="TEST-UNIT-001",
        severity="R0",
        status="FAIL",
        kind="demonstrated",
        summary="suite failed",
        location="src/x.py",
        proposal="fix it",
        acceptance_test="pytest ok",
    )
    readiness = {
        "schema_version": 1,
        "valid": True,
        "policy_digest": "sha256:" + ("b" * 64),
        "maturity": "P1",
        "scores": {"R": 50.0},
        "blocking_failures": 1,
        "pending": 1,
        "by_criterion": {
            "TEST-UNIT-001": {
                "status": "FAIL",
                "weight": 1,
                "blocking": True,
                "reason": "suite failed",
            }
        },
        "commit_sha": "offline",
    }
    (evidence / "readiness.json").write_text(json.dumps(readiness), encoding="utf-8")
    (evidence / "findings.json").write_text(json.dumps([finding]), encoding="utf-8")
    out = tmp_path / "out"
    code = main(
        [
            "roadmap",
            "--repo",
            str(repo),
            "--evidence",
            str(evidence),
            "--dry-run",
            "--out",
            str(out),
        ]
    )
    assert code == 0
    for name in (
        "roadmap.md",
        "report.md",
        "roadmap.json",
        "report.json",
        "findings.json",
        "issue_proposals.json",
    ):
        assert (out / name).is_file()
    proposals = json.loads((out / "issue_proposals.json").read_text(encoding="utf-8"))
    assert proposals["proposals"][0]["github_issue"] is None
    assert proposals["proposals"][0]["dry_run"] is True


def test_cli_roadmap_rejects_out_inside_repo(tmp_path: Path) -> None:
    repo = tmp_path / "repo"
    repo.mkdir()
    evidence = tmp_path / "evidence"
    evidence.mkdir()
    (evidence / "readiness.json").write_text(
        json.dumps(
            {
                "valid": True,
                "scores": {},
                "by_criterion": {},
                "commit_sha": "x",
                "blocking_failures": 0,
                "pending": 0,
            }
        ),
        encoding="utf-8",
    )
    code = main(
        [
            "roadmap",
            "--repo",
            str(repo),
            "--evidence",
            str(evidence),
            "--dry-run",
            "--out",
            str(repo / "nested"),
        ]
    )
    assert code == 2
