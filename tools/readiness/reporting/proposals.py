"""Dry-run issue proposals from findings (never creates GitHub issues)."""

from __future__ import annotations

import json
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from jsonschema import Draft202012Validator

from readiness.evidence.normalize import fingerprint, redact_secrets
from readiness.findings.dedup import ensure_fingerprint, normalize_location

ROOT = Path(__file__).resolve().parents[3]
SCHEMAS = ROOT / "config" / "readiness" / "schemas"


def _validator() -> Draft202012Validator:
    return Draft202012Validator(json.loads((SCHEMAS / "issue_proposal.schema.json").read_text(encoding="utf-8")))


def validate_issue_proposal(doc: Mapping[str, Any]) -> None:
    _validator().validate(dict(doc))


def make_issue_proposal(
    finding: Mapping[str, Any],
    *,
    evidence_sha: str | None = None,
    depends_on: Sequence[str] | None = None,
    risks: Sequence[str] | None = None,
) -> dict[str, Any]:
    """Build a schema-valid dry-run issue proposal. ``github_issue`` is always null."""
    fp = ensure_fingerprint(finding)
    criterion = str(finding.get("criterion_id") or "")
    severity = str(finding.get("severity") or "R2")
    summary = redact_secrets(str(finding.get("summary") or "").strip())
    if not summary:
        raise ValueError("finding requires summary for issue proposal")
    kind = str(finding.get("kind") or "hypothesis")
    if kind not in {"demonstrated", "hypothesis"}:
        kind = "hypothesis"
    loc = finding.get("location")
    location = normalize_location(loc) if isinstance(loc, str) else ""
    proposal = finding.get("proposal")
    solution = proposal if isinstance(proposal, str) and proposal.strip() else None
    acceptance = finding.get("acceptance_test")
    acceptance_test = acceptance if isinstance(acceptance, str) and acceptance.strip() else None
    objective = solution or summary
    title = f"[{severity}] {criterion}: {summary}" if criterion else f"[{severity}] {summary}"
    if len(title) > 120:
        title = title[:117] + "..."

    doc: dict[str, Any] = {
        "schema_version": 1,
        "title": title,
        "objective": objective,
        "evidence_sha": evidence_sha,
        "files": [location] if location else [],
        "solution": solution,
        "acceptance_test": acceptance_test,
        "risks": list(risks or []),
        "dependencies": list(depends_on or []),
        "dod_criterion": criterion or "UNKNOWN",
        "fingerprint": fp,
        "finding_id": finding.get("finding_id") if isinstance(finding.get("finding_id"), str) else None,
        "kind": kind,
        "severity": severity if severity in {"R0", "R1", "R2", "R3"} else "R2",
        "dry_run": True,
        "github_issue": None,
    }
    validate_issue_proposal(doc)
    return doc


def upsert_proposals(
    existing: Sequence[Mapping[str, Any]],
    incoming: Sequence[Mapping[str, Any]],
) -> list[dict[str, Any]]:
    """Idempotent merge by fingerprint (incoming wins field updates; order stable)."""
    by_fp: dict[str, dict[str, Any]] = {}
    order: list[str] = []
    for raw in list(existing) + list(incoming):
        doc = dict(raw)
        doc["dry_run"] = True
        doc["github_issue"] = None
        validate_issue_proposal(doc)
        fp = str(doc["fingerprint"])
        if fp not in by_fp:
            order.append(fp)
        by_fp[fp] = doc
    return [by_fp[fp] for fp in order]


def proposal_index_key(*parts: str) -> str:
    """Stable secondary key for indexing proposals beyond finding fingerprint."""
    return fingerprint(*parts)
