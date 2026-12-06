"""Extract planning findings from readiness / evidence documents."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Any

from readiness.evidence.normalize import make_finding
from readiness.findings.dedup import deduplicate_findings


def findings_from_readiness(readiness: Mapping[str, Any]) -> list[dict[str, Any]]:
    """Build demonstrated findings for non-PASS criteria (skip PASS/N/A)."""
    by_criterion = readiness.get("by_criterion") or {}
    if not isinstance(by_criterion, Mapping):
        return []
    out: list[dict[str, Any]] = []
    for criterion_id, meta in by_criterion.items():
        if not isinstance(meta, Mapping):
            continue
        status = str(meta.get("status") or "UNKNOWN")
        if status in {"PASS", "N/A"}:
            continue
        blocking = bool(meta.get("blocking"))
        severity = "R0" if blocking else "R1"
        reason = str(meta.get("reason") or status)
        out.append(
            make_finding(
                criterion_id=str(criterion_id),
                severity=severity,
                status=status,
                kind="demonstrated",
                summary=reason,
                evidence_ids=[],
                location=None,
                tool="readiness.evaluation",
                proposal=None,
                acceptance_test=f"criterion {criterion_id} status PASS with fresh evidence",
            )
        )
    return deduplicate_findings(out)


def findings_from_evidence_adapters(evidence: Mapping[str, Any]) -> list[dict[str, Any]]:
    """Collect adapter-embedded findings if present; ignore empty lists."""
    adapters = evidence.get("adapters") or []
    if not isinstance(adapters, Sequence):
        return []
    collected: list[dict[str, Any]] = []
    for adapter in adapters:
        if not isinstance(adapter, Mapping):
            continue
        raw_findings = adapter.get("findings") or []
        if not isinstance(raw_findings, Sequence):
            continue
        for item in raw_findings:
            if isinstance(item, Mapping):
                collected.append(dict(item))
    if not collected:
        return []
    return deduplicate_findings(collected)


def collect_findings(
    *,
    readiness: Mapping[str, Any] | None = None,
    evidence: Mapping[str, Any] | None = None,
    explicit: Sequence[Mapping[str, Any]] | None = None,
) -> list[dict[str, Any]]:
    """Merge explicit + adapter + readiness-derived findings, then dedup."""
    merged: list[dict[str, Any]] = []
    if explicit:
        merged.extend(dict(x) for x in explicit)
    if evidence:
        merged.extend(findings_from_evidence_adapters(evidence))
    if readiness:
        merged.extend(findings_from_readiness(readiness))
    return deduplicate_findings(merged)
