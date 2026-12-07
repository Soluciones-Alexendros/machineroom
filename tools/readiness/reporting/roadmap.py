"""Generate roadmap.md / roadmap JSON from findings + DAG planner."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

from readiness.findings.dedup import deduplicate_findings, ensure_fingerprint
from readiness.planning.dag import PlanNode, plan_order, priority_index
from readiness.reporting.proposals import make_issue_proposal, upsert_proposals
from readiness.reporting.report import build_report_document, render_report_md


@dataclass(frozen=True)
class RoadmapBundle:
    findings: list[dict[str, Any]]
    nodes: list[PlanNode]
    ordered_ids: list[str]
    proposals: list[dict[str, Any]]
    roadmap: dict[str, Any]
    report: dict[str, Any]
    roadmap_md: str
    report_md: str


def findings_to_plan_nodes(
    findings: Sequence[Mapping[str, Any]],
    *,
    deps: Mapping[str, Sequence[str]] | None = None,
    metrics: Mapping[str, Mapping[str, int]] | None = None,
) -> list[PlanNode]:
    """Map findings to PlanNodes keyed by fingerprint (stable id)."""
    deps = deps or {}
    metrics = metrics or {}
    nodes: list[PlanNode] = []
    for finding in findings:
        fp = ensure_fingerprint(finding)
        meta = metrics.get(fp) or metrics.get(str(finding.get("finding_id") or "")) or {}
        depends = tuple(deps.get(fp) or deps.get(str(finding.get("finding_id") or "")) or ())
        nodes.append(
            PlanNode(
                node_id=fp,
                severity=str(finding.get("severity") or "R2"),
                impact=int(meta.get("impact", 3)),
                exposure=int(meta.get("exposure", 3)),
                effort=int(meta.get("effort", 3)),
                depends_on=depends,
                finding_id=str(finding.get("finding_id")) if finding.get("finding_id") else None,
            )
        )
    return nodes


def build_roadmap_document(
    *,
    ordered_ids: Sequence[str],
    findings: Sequence[Mapping[str, Any]],
    proposals: Sequence[Mapping[str, Any]],
    nodes: Sequence[PlanNode],
    commit_sha: str | None = None,
) -> dict[str, Any]:
    by_fp = {ensure_fingerprint(f): dict(f) for f in findings}
    by_node = {n.node_id: n for n in nodes}
    tasks: list[dict[str, Any]] = []
    for index, node_id in enumerate(ordered_ids, start=1):
        finding = by_fp.get(node_id, {})
        node = by_node[node_id]
        tasks.append(
            {
                "order": index,
                "node_id": node_id,
                "finding_id": finding.get("finding_id"),
                "criterion_id": finding.get("criterion_id"),
                "severity": node.severity,
                "priority_index": priority_index(node),
                "depends_on": list(node.depends_on),
                "summary": finding.get("summary"),
                "kind": finding.get("kind"),
                "acceptance_test": finding.get("acceptance_test"),
                "fingerprint": node_id,
            }
        )
    return {
        "schema_version": 1,
        "kind": "corrective_roadmap",
        "commit_sha": commit_sha or "offline",
        "dry_run": True,
        "task_count": len(tasks),
        "ordered_ids": list(ordered_ids),
        "tasks": tasks,
        "proposals": [dict(p) for p in proposals],
    }


def render_roadmap_md(roadmap: Mapping[str, Any]) -> str:
    lines = [
        "# Corrective roadmap",
        "",
        f"- commit: `{roadmap.get('commit_sha')}`",
        f"- dry_run: `{roadmap.get('dry_run')}`",
        f"- tasks: `{roadmap.get('task_count')}`",
        "",
        "## Ordered tasks",
        "",
    ]
    tasks = roadmap.get("tasks") or []
    if not tasks:
        lines.append("_No corrective tasks._")
    else:
        lines.append("| # | Severity | Criterion | Fingerprint | Depends | Summary |")
        lines.append("| ---: | --- | --- | --- | --- | --- |")
        for task in tasks:
            deps = ", ".join(f"`{d[:8]}`" for d in (task.get("depends_on") or [])) or "—"
            lines.append(
                f"| {task.get('order')} | {task.get('severity')} | "
                f"`{task.get('criterion_id')}` | `{str(task.get('fingerprint', ''))[:12]}` | "
                f"{deps} | {_cell(task.get('summary'))} |"
            )
    lines.extend(["", "## Issue proposals (dry-run only)", ""])
    proposals = roadmap.get("proposals") or []
    if not proposals:
        lines.append("_No proposals. GitHub issues are never created by this command._")
    else:
        for prop in proposals:
            lines.append(
                f"1. **{prop.get('title')}** — fingerprint `{prop.get('fingerprint')}` "
                f"(github_issue={prop.get('github_issue')!r}, dry_run={prop.get('dry_run')})"
            )
    lines.append("")
    return "\n".join(lines)


def generate_roadmap_bundle(  # noqa: PLR0913  # public API: keyword-only roadmap inputs
    *,
    findings: Sequence[Mapping[str, Any]],
    readiness: Mapping[str, Any] | None = None,
    deps: Mapping[str, Sequence[str]] | None = None,
    metrics: Mapping[str, Mapping[str, int]] | None = None,
    existing_proposals: Sequence[Mapping[str, Any]] | None = None,
    evidence_sha: str | None = None,
    commit_sha: str | None = None,
) -> RoadmapBundle:
    """Dedup → DAG → proposals → report/roadmap documents (dry-run)."""
    deduped = deduplicate_findings(findings)
    nodes = findings_to_plan_nodes(deduped, deps=deps, metrics=metrics)
    ordered = plan_order(nodes) if nodes else []
    by_fp = {ensure_fingerprint(f): f for f in deduped}
    incoming = []
    for node_id in ordered:
        finding = by_fp[node_id]
        node = next(n for n in nodes if n.node_id == node_id)
        incoming.append(
            make_issue_proposal(
                finding,
                evidence_sha=evidence_sha or commit_sha,
                depends_on=node.depends_on,
            )
        )
    proposals = upsert_proposals(existing_proposals or [], incoming)
    sha = commit_sha or (readiness or {}).get("commit_sha") or "offline"
    roadmap_doc = build_roadmap_document(
        ordered_ids=ordered,
        findings=deduped,
        proposals=proposals,
        nodes=nodes,
        commit_sha=str(sha),
    )
    report_doc = build_report_document(
        readiness=readiness or {},
        findings=deduped,
        proposals=proposals,
        commit_sha=str(sha),
    )
    return RoadmapBundle(
        findings=deduped,
        nodes=nodes,
        ordered_ids=ordered,
        proposals=proposals,
        roadmap=roadmap_doc,
        report=report_doc,
        roadmap_md=render_roadmap_md(roadmap_doc),
        report_md=render_report_md(report_doc),
    )


def _cell(value: Any) -> str:
    text = str(value or "").replace("|", "\\|").replace("\n", " ")
    return text if len(text) <= 80 else text[:77] + "..."
