"""Run activated (+ inactive stub) adapters and map results to evaluator evidence."""

from __future__ import annotations

from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from readiness.adapters import ALL_ADAPTERS, AdapterResult
from readiness.catalog import load_catalog
from readiness.discovery import build_plan
from readiness.evaluation.engine import CriterionEvidence, EvaluationResult, evaluate
from readiness.evidence.normalize import redact_secrets
from readiness.exceptions_loader import load_exceptions, merge_exceptions


def run_adapters(root: Path, *, offline: bool = True) -> list[AdapterResult]:
    results: list[AdapterResult] = []
    for adapter in ALL_ADAPTERS:
        result = adapter.run(root, offline=offline)
        result.reason = redact_secrets(result.reason)
        results.append(result)
    return results


def evidence_document(
    root: Path,
    results: list[AdapterResult],
    *,
    commit_sha: str,
) -> dict[str, Any]:
    items = []
    for r in results:
        items.append(
            {
                "adapter_id": r.adapter_id,
                "criterion_id": r.criterion_id,
                "status": r.status,
                "reason": redact_secrets(r.reason),
                "activated": r.activated,
                "artifact_present": r.artifact_present,
                "evidence": r.evidence,
                "findings": r.findings,
            }
        )
    return {
        "schema_version": 1,
        "root": str(root),
        "commit_sha": commit_sha,
        "observed_at": datetime.now(UTC).isoformat(),
        "adapters": items,
    }


def evidence_by_criterion(
    results: list[AdapterResult],
    *,
    commit_sha: str,
) -> dict[str, list[CriterionEvidence]]:
    by_c: dict[str, list[CriterionEvidence]] = {}
    now = datetime.now(UTC)
    for r in results:
        if not r.criterion_id:
            continue
        by_c.setdefault(r.criterion_id, []).append(
            CriterionEvidence(
                status=r.status,
                commit_sha=commit_sha,
                observed_at=now,
                reason=r.reason,
                tool_error=r.status == "ERROR",
            )
        )
    return by_c


def evaluate_repo(
    root: Path,
    *,
    evidence_results: list[AdapterResult] | None = None,
    commit_sha: str = "offline",
    maturity: str = "P1",
    offline: bool = True,
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any], EvaluationResult]:
    plan = build_plan(root)
    results = evidence_results if evidence_results is not None else run_adapters(root, offline=offline)
    evidence_doc = evidence_document(root, results, commit_sha=commit_sha)
    catalog = load_catalog()
    profiles = list(plan.get("validation_profiles_draft") or ["common"])
    by_c = evidence_by_criterion(results, commit_sha=commit_sha)
    by_c = merge_exceptions(by_c, load_exceptions(root))
    evaluation = evaluate(
        catalog,
        validation_profiles=profiles,
        maturity=maturity,
        expected_commit=commit_sha,
        evidence_by_criterion=by_c,
    )
    readiness_doc = {
        "schema_version": 1,
        "valid": evaluation.valid,
        "policy_digest": evaluation.policy_digest,
        "maturity": evaluation.maturity,
        "scores": evaluation.scores,
        "blocking_failures": evaluation.blocking_failures,
        "pending": evaluation.pending,
        "reason": evaluation.reason,
        "by_criterion": evaluation.by_criterion,
        "validation_profiles_draft": profiles,
        "commit_sha": commit_sha,
    }
    return plan, evidence_doc, readiness_doc, evaluation
