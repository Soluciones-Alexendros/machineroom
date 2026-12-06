"""Schema-only integration for DoD / agentic-loop consumers.

Consumers may supply findings (validated against finding.schema.json).
They MUST NOT mutate evaluation verdicts (criterion status / scores).
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from copy import deepcopy
from dataclasses import dataclass
from typing import Any

from readiness.evidence.normalize import make_finding, validate_finding
from readiness.findings.dedup import deduplicate_findings, ensure_fingerprint

ALLOWED_CONSUMERS = frozenset(
    {
        "project-definition-of-done",
        "plan-agentic-loop",
    }
)


class ConsumerError(ValueError):
    """Invalid consumer id, schema violation, or attempted verdict mutation."""


@dataclass(frozen=True)
class ConsumerBundle:
    consumer_id: str
    findings: list[dict[str, Any]]
    evaluation_by_criterion: dict[str, dict[str, Any]]


def _normalize_finding(raw: Mapping[str, Any]) -> dict[str, Any]:
    """Coerce consumer payload into a schema-valid finding."""
    summary = str(raw.get("summary") or "").strip()
    if not summary:
        raise ConsumerError("consumer finding missing summary")
    kind = str(raw.get("kind") or "hypothesis")
    if kind not in {"demonstrated", "hypothesis"}:
        raise ConsumerError(f"invalid finding kind: {kind}")
    status = str(raw.get("status") or "UNKNOWN")
    if status not in {"PASS", "FAIL", "UNKNOWN", "ERROR", "N/A"}:
        raise ConsumerError(f"invalid finding status: {status}")
    severity = str(raw.get("severity") or "R2")
    if severity not in {"R0", "R1", "R2", "R3"}:
        raise ConsumerError(f"invalid severity: {severity}")

    loc = raw.get("location")
    location = loc if isinstance(loc, str) else None
    evidence_ids = list(raw.get("evidence_ids") or [])
    if not all(isinstance(x, str) for x in evidence_ids):
        raise ConsumerError("evidence_ids must be strings")

    finding = make_finding(
        criterion_id=str(raw.get("criterion_id") or ""),
        severity=severity,
        status=status,
        kind=kind,
        summary=summary,
        evidence_ids=evidence_ids,
        location=location,
        tool=raw.get("tool") if isinstance(raw.get("tool"), (str, type(None))) else None,
        proposal=raw.get("proposal") if isinstance(raw.get("proposal"), (str, type(None))) else None,
        acceptance_test=raw.get("acceptance_test")
        if isinstance(raw.get("acceptance_test"), (str, type(None)))
        else None,
    )
    # Preserve consumer fingerprint when already schema-shaped and matching.
    existing_fp = raw.get("fingerprint")
    if isinstance(existing_fp, str) and len(existing_fp) >= 8:
        finding["fingerprint"] = existing_fp
        finding["finding_id"] = str(raw.get("finding_id") or f"F-{existing_fp[:12]}")
        validate_finding(finding)
    else:
        ensure_fingerprint(finding)
    return finding


def validate_consumer_findings(
    raw_findings: Sequence[Mapping[str, Any]],
    *,
    consumer_id: str,
) -> list[dict[str, Any]]:
    """Validate AI/consumer findings against finding schema; dedup result."""
    if consumer_id not in ALLOWED_CONSUMERS:
        raise ConsumerError(f"unsupported consumer {consumer_id!r}; allowed: {', '.join(sorted(ALLOWED_CONSUMERS))}")
    normalized = [_normalize_finding(item) for item in raw_findings]
    return deduplicate_findings(normalized)


def assert_verdicts_unchanged(
    before: Mapping[str, Mapping[str, Any]],
    after: Mapping[str, Mapping[str, Any]],
) -> None:
    """Reject any mutation of criterion status (or score-bearing fields)."""
    before_ids = set(before)
    after_ids = set(after)
    if before_ids != after_ids:
        raise ConsumerError(
            "consumer must not add/remove criteria in evaluation_by_criterion: "
            f"added={sorted(after_ids - before_ids)} removed={sorted(before_ids - after_ids)}"
        )
    for cid in sorted(before_ids):
        b_status = before[cid].get("status")
        a_status = after[cid].get("status")
        if b_status != a_status:
            raise ConsumerError(f"consumer must not mutate verdict for {cid}: {b_status!r} -> {a_status!r}")
        for key in ("weight", "blocking", "score"):
            if key in before[cid] and before[cid].get(key) != after[cid].get(key):
                raise ConsumerError(f"consumer must not mutate {key} for {cid}")


def integrate_consumer_output(
    *,
    consumer_id: str,
    findings: Sequence[Mapping[str, Any]],
    evaluation_by_criterion: Mapping[str, Mapping[str, Any]],
    mutated_evaluation: Mapping[str, Mapping[str, Any]] | None = None,
) -> ConsumerBundle:
    """Return validated findings + deep copy of evaluation; refuse verdict writes.

    If ``mutated_evaluation`` is supplied (e.g. consumer tried to rewrite statuses),
    compare against the original and raise ``ConsumerError``.
    """
    validated = validate_consumer_findings(findings, consumer_id=consumer_id)
    snapshot = {cid: dict(meta) for cid, meta in evaluation_by_criterion.items()}
    if mutated_evaluation is not None:
        assert_verdicts_unchanged(snapshot, {cid: dict(meta) for cid, meta in mutated_evaluation.items()})
    return ConsumerBundle(
        consumer_id=consumer_id,
        findings=validated,
        evaluation_by_criterion=deepcopy(snapshot),
    )
