"""Generate report.md and report JSON from readiness + findings."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Any


def build_report_document(
    *,
    readiness: Mapping[str, Any],
    findings: Sequence[Mapping[str, Any]],
    proposals: Sequence[Mapping[str, Any]] | None = None,
    commit_sha: str | None = None,
) -> dict[str, Any]:
    """Structured report used for JSON export and markdown rendering."""
    scores = dict(readiness.get("scores") or {})
    by_criterion = readiness.get("by_criterion") or {}
    status_counts: dict[str, int] = {}
    for meta in by_criterion.values() if isinstance(by_criterion, Mapping) else []:
        status = str(meta.get("status") or "UNKNOWN")
        status_counts[status] = status_counts.get(status, 0) + 1

    return {
        "schema_version": 1,
        "kind": "readiness_report",
        "commit_sha": commit_sha or readiness.get("commit_sha") or "offline",
        "valid": bool(readiness.get("valid", False)),
        "policy_digest": readiness.get("policy_digest"),
        "maturity": readiness.get("maturity"),
        "scores": scores,
        "blocking_failures": readiness.get("blocking_failures", 0),
        "pending": readiness.get("pending", 0),
        "status_counts": dict(sorted(status_counts.items())),
        "finding_count": len(findings),
        "findings": [dict(f) for f in findings],
        "proposal_count": len(proposals or []),
        "proposals": [dict(p) for p in (proposals or [])],
        "hypothesis_count": sum(1 for f in findings if f.get("kind") == "hypothesis"),
        "demonstrated_count": sum(1 for f in findings if f.get("kind") == "demonstrated"),
    }


def render_report_md(report: Mapping[str, Any]) -> str:
    """Render human-readable report.md."""
    scores = report.get("scores") or {}
    lines = [
        "# Readiness report",
        "",
        f"- commit: `{report.get('commit_sha')}`",
        f"- valid: `{report.get('valid')}`",
        f"- policy_digest: `{report.get('policy_digest')}`",
        f"- maturity: `{report.get('maturity')}`",
        f"- blocking_failures: `{report.get('blocking_failures')}`",
        f"- pending: `{report.get('pending')}`",
        "",
        "## Scores",
        "",
    ]
    if scores:
        for key in sorted(scores):
            lines.append(f"- **{key}**: {scores[key]}")
    else:
        lines.append("_No scores._")
    lines.extend(["", "## Status counts", ""])
    counts = report.get("status_counts") or {}
    if counts:
        for status, count in counts.items():
            lines.append(f"- {status}: {count}")
    else:
        lines.append("_No criteria._")

    lines.extend(
        [
            "",
            "## Findings",
            "",
            f"Total: {report.get('finding_count', 0)} "
            f"(demonstrated={report.get('demonstrated_count', 0)}, "
            f"hypothesis={report.get('hypothesis_count', 0)})",
            "",
        ]
    )
    findings = report.get("findings") or []
    if not findings:
        lines.append("_No open findings._")
    else:
        lines.append("| Fingerprint | Criterion | Severity | Status | Kind | Summary |")
        lines.append("| --- | --- | --- | --- | --- | --- |")
        for finding in findings:
            lines.append(
                f"| `{finding.get('fingerprint', '')[:12]}` | "
                f"`{finding.get('criterion_id')}` | {finding.get('severity')} | "
                f"{finding.get('status')} | {finding.get('kind')} | "
                f"{_cell(finding.get('summary'))} |"
            )

    lines.extend(["", "## Issue proposals (dry-run)", ""])
    proposals = report.get("proposals") or []
    if not proposals:
        lines.append("_No proposals._")
    else:
        for prop in proposals:
            lines.append(f"- `{prop.get('fingerprint', '')[:12]}` — {prop.get('title')} _(dry-run)_")
    lines.append("")
    return "\n".join(lines)


def _cell(value: Any) -> str:
    text = str(value or "").replace("|", "\\|").replace("\n", " ")
    return text if len(text) <= 80 else text[:77] + "..."
