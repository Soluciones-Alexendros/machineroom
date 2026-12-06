"""Deterministic readiness evaluator (statuses, weights, scores)."""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Any, Iterable

from readiness.catalog import Catalog, Criterion, select_criteria

STATUSES = ("PASS", "FAIL", "UNKNOWN", "ERROR", "N/A")
# Aggregation priority: worst wins among multi-evidence for one criterion.
RANK = {"FAIL": 0, "ERROR": 1, "UNKNOWN": 2, "PASS": 3, "N/A": 4}


@dataclass
class CriterionEvidence:
    status: str
    commit_sha: str | None = None
    observed_at: datetime | None = None
    expires_at: datetime | None = None
    reason: str = ""
    na_rule: str | None = None
    na_justification: str | None = None
    tool_error: bool = False


@dataclass
class EvaluationResult:
    valid: bool
    policy_digest: str
    maturity: str
    scores: dict[str, float]
    blocking_failures: int
    pending: int
    by_criterion: dict[str, dict[str, Any]] = field(default_factory=dict)
    reason: str = ""


def _parse_ts(value: str | datetime | None) -> datetime | None:
    if value is None:
        return None
    if isinstance(value, datetime):
        return value if value.tzinfo else value.replace(tzinfo=timezone.utc)
    text = value.replace("Z", "+00:00")
    return datetime.fromisoformat(text)


def aggregate_statuses(statuses: Iterable[str]) -> str:
    items = list(statuses)
    if not items:
        return "UNKNOWN"
    return min(items, key=lambda s: RANK.get(s, 99))


def resolve_criterion_status(
    criterion: Criterion,
    evidences: list[CriterionEvidence],
    *,
    expected_commit: str,
    now: datetime | None = None,
) -> tuple[str, str]:
    now = now or datetime.now(timezone.utc)
    if not evidences:
        return "UNKNOWN", "no evidence"
    resolved: list[str] = []
    reasons: list[str] = []
    for ev in evidences:
        if ev.status == "N/A":
            if not ev.na_rule or not ev.na_justification:
                resolved.append("ERROR")
                reasons.append("N/A without verified rule and justification")
                continue
            resolved.append("N/A")
            reasons.append(ev.reason or "N/A justified")
            continue
        if ev.tool_error or ev.status == "ERROR":
            resolved.append("ERROR")
            reasons.append(ev.reason or "tool error")
            continue
        if ev.commit_sha and ev.commit_sha != expected_commit:
            resolved.append("ERROR")
            reasons.append(f"evidence commit {ev.commit_sha} != {expected_commit}")
            continue
        if ev.expires_at and ev.expires_at < now:
            resolved.append("UNKNOWN")
            reasons.append("evidence expired")
            continue
        if criterion.freshness_hours is not None and ev.observed_at is not None:
            age_h = (now - ev.observed_at).total_seconds() / 3600.0
            if age_h > criterion.freshness_hours:
                resolved.append("UNKNOWN")
                reasons.append("evidence stale vs freshness_hours")
                continue
        if ev.status not in STATUSES:
            resolved.append("ERROR")
            reasons.append(f"invalid status {ev.status}")
            continue
        resolved.append(ev.status)
        if ev.reason:
            reasons.append(ev.reason)
    status = aggregate_statuses(resolved)
    return status, "; ".join(reasons) if reasons else status


def evaluate(
    catalog: Catalog,
    *,
    validation_profiles: list[str],
    maturity: str,
    expected_commit: str,
    evidence_by_criterion: dict[str, list[CriterionEvidence]],
    now: datetime | None = None,
) -> EvaluationResult:
    selected = select_criteria(
        catalog,
        validation_profiles=validation_profiles,
        maturity=maturity,
    )
    by_criterion: dict[str, dict[str, Any]] = {}
    applicable: list[Criterion] = []
    for cid, crit in selected.items():
        status, reason = resolve_criterion_status(
            crit,
            evidence_by_criterion.get(cid, []),
            expected_commit=expected_commit,
            now=now,
        )
        by_criterion[cid] = {
            "status": status,
            "weight": crit.weight,
            "blocking": crit.blocking,
            "domain": crit.domain,
            "reason": reason,
        }
        if status != "N/A":
            applicable.append(crit)

    d = sum(c.weight for c in applicable)
    if d == 0:
        return EvaluationResult(
            valid=False,
            policy_digest=catalog.policy_digest,
            maturity=maturity,
            scores={"R": 0.0, "E": 0.0, "D": 0.0},
            blocking_failures=0,
            pending=0,
            by_criterion=by_criterion,
            reason="D=0: evaluation invalid",
        )

    pass_w = sum(
        by_criterion[c.id]["weight"]
        for c in applicable
        if by_criterion[c.id]["status"] == "PASS"
    )
    decided_w = sum(
        by_criterion[c.id]["weight"]
        for c in applicable
        if by_criterion[c.id]["status"] in {"PASS", "FAIL"}
    )
    blocking = sum(
        1
        for c in applicable
        if c.blocking and by_criterion[c.id]["status"] != "PASS"
    )
    pending = sum(1 for c in applicable if by_criterion[c.id]["status"] != "PASS")
    return EvaluationResult(
        valid=True,
        policy_digest=catalog.policy_digest,
        maturity=maturity,
        scores={
            "R": 100.0 * pass_w / d,
            "E": 100.0 * decided_w / d,
            "D": float(d),
        },
        blocking_failures=blocking,
        pending=pending,
        by_criterion=by_criterion,
    )
