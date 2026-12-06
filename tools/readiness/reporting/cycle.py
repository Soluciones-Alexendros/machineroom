"""Fixture cycle: detect → plan → revalidate → close findings (no GitHub / no verdict writes)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from typing import Any

from readiness.evidence.normalize import fingerprint
from readiness.findings.dedup import deduplicate_findings, ensure_fingerprint, normalize_location
from readiness.reporting.roadmap import RoadmapBundle, generate_roadmap_bundle


@dataclass
class CycleResult:
    detected: list[dict[str, Any]]
    bundle: RoadmapBundle
    revalidated: list[dict[str, Any]]
    closed_fingerprints: list[str] = field(default_factory=list)
    open_fingerprints: list[str] = field(default_factory=list)
    closed_findings: list[dict[str, Any]] = field(default_factory=list)
    open_findings: list[dict[str, Any]] = field(default_factory=list)

    @property
    def all_closed(self) -> bool:
        return bool(self.detected) and not self.open_fingerprints


def closure_key(finding: Mapping[str, Any]) -> str:
    """Stable identity across status/proposal changes: criterion + location + summary."""
    criterion = str(finding.get("criterion_id") or "")
    loc = finding.get("location")
    location = normalize_location(loc if isinstance(loc, str) else None)
    summary = finding.get("summary")
    summary_text = summary.strip() if isinstance(summary, str) else ""
    return fingerprint(criterion, location, summary_text)


def _index_by_closure_key(findings: Sequence[Mapping[str, Any]]) -> dict[str, dict[str, Any]]:
    return {closure_key(f): dict(f) for f in findings}


def close_findings_after_revalidation(
    planned: Sequence[Mapping[str, Any]],
    revalidated: Sequence[Mapping[str, Any]],
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Close planned findings whose revalidation status is PASS (same closure key).

    Matching uses ``closure_key`` (criterion + location + summary), not the public
    fingerprint (includes status) and not dedup_key (prefers proposal over summary).
    UNKNOWN/FAIL/ERROR remain open.
    """
    planned_dedup = deduplicate_findings(planned)
    reval_index = _index_by_closure_key(deduplicate_findings(revalidated))
    closed: list[dict[str, Any]] = []
    open_: list[dict[str, Any]] = []
    for finding in planned_dedup:
        after = reval_index.get(closure_key(finding))
        if after is not None and after.get("status") == "PASS":
            closed.append(dict(finding))
        else:
            open_.append(dict(finding))
    return closed, open_


def run_detect_plan_revalidate_cycle(  # noqa: PLR0913  # fixture cycle kwargs mirror generate_roadmap_bundle
    initial_findings: Sequence[Mapping[str, Any]],
    revalidation_findings: Sequence[Mapping[str, Any]],
    *,
    readiness: Mapping[str, Any] | None = None,
    deps: Mapping[str, Sequence[str]] | None = None,
    metrics: Mapping[str, Mapping[str, int]] | None = None,
    evidence_sha: str | None = None,
    commit_sha: str | None = None,
) -> CycleResult:
    """Full fixture cycle without mutating evaluation verdicts or creating issues."""
    detected = deduplicate_findings(initial_findings)
    bundle = generate_roadmap_bundle(
        findings=detected,
        readiness=readiness,
        deps=deps,
        metrics=metrics,
        evidence_sha=evidence_sha,
        commit_sha=commit_sha,
    )
    revalidated = deduplicate_findings(revalidation_findings)
    closed, open_ = close_findings_after_revalidation(bundle.findings, revalidated)
    return CycleResult(
        detected=detected,
        bundle=bundle,
        revalidated=revalidated,
        closed_fingerprints=[ensure_fingerprint(f) for f in closed],
        open_fingerprints=[ensure_fingerprint(f) for f in open_],
        closed_findings=closed,
        open_findings=open_,
    )
