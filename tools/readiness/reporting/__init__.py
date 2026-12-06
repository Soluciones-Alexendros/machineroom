"""Readiness reporting: report.md, roadmap.md, JSON, dry-run proposals."""

from readiness.reporting.consumers import (
    ALLOWED_CONSUMERS,
    ConsumerBundle,
    ConsumerError,
    assert_verdicts_unchanged,
    integrate_consumer_output,
    validate_consumer_findings,
)
from readiness.reporting.cycle import (
    CycleResult,
    close_findings_after_revalidation,
    closure_key,
    run_detect_plan_revalidate_cycle,
)
from readiness.reporting.proposals import make_issue_proposal, upsert_proposals, validate_issue_proposal
from readiness.reporting.report import build_report_document, render_report_md
from readiness.reporting.roadmap import RoadmapBundle, generate_roadmap_bundle, render_roadmap_md

__all__ = [
    "ALLOWED_CONSUMERS",
    "ConsumerBundle",
    "ConsumerError",
    "CycleResult",
    "RoadmapBundle",
    "assert_verdicts_unchanged",
    "build_report_document",
    "close_findings_after_revalidation",
    "closure_key",
    "generate_roadmap_bundle",
    "integrate_consumer_output",
    "make_issue_proposal",
    "render_report_md",
    "render_roadmap_md",
    "run_detect_plan_revalidate_cycle",
    "upsert_proposals",
    "validate_consumer_findings",
    "validate_issue_proposal",
]
