"""Load formal criterion exceptions from docs/readiness/exceptions.yaml (not PASS)."""

from __future__ import annotations

from datetime import UTC, date, datetime
from pathlib import Path
from typing import Any

from readiness.evaluation.engine import CriterionEvidence

EXCEPTIONS_REL = "docs/readiness/exceptions.yaml"


def _parse_expiry(raw: str) -> date:
    return date.fromisoformat(raw.strip())


def load_exceptions(root: Path, *, now: datetime | None = None) -> dict[str, list[CriterionEvidence]]:
    """Return N/A (or justified) evidence keyed by criterion_id. Expired entries are skipped."""
    now = now or datetime.now(UTC)
    path = root / EXCEPTIONS_REL
    if not path.is_file():
        return {}
    try:
        import yaml  # type: ignore[import-untyped]
    except ImportError:
        return {}
    try:
        data = yaml.safe_load(path.read_text(encoding="utf-8"))
    except OSError:
        return {}
    if not isinstance(data, dict):
        return {}
    items = data.get("items")
    if not isinstance(items, list):
        return {}
    by_c: dict[str, list[CriterionEvidence]] = {}
    for item in items:
        if not isinstance(item, dict):
            continue
        cid = item.get("criterion_id")
        if not isinstance(cid, str) or not cid.strip():
            continue
        status = str(item.get("status") or "N/A").upper()
        if status != "N/A":
            continue
        na_rule = item.get("na_rule")
        na_just = item.get("na_justification")
        if not isinstance(na_rule, str) or not isinstance(na_just, str):
            continue
        expiry_raw = item.get("expires")
        if expiry_raw is not None:
            try:
                if isinstance(expiry_raw, date) and not isinstance(expiry_raw, datetime):
                    exp_day = expiry_raw
                elif isinstance(expiry_raw, str):
                    exp_day = _parse_expiry(expiry_raw)
                else:
                    continue
                if exp_day < now.date():
                    continue
            except ValueError:
                continue
        reason = str(item.get("reason") or na_just)
        by_c.setdefault(cid, []).append(
            CriterionEvidence(
                status="N/A",
                reason=reason,
                na_rule=na_rule,
                na_justification=na_just,
                observed_at=now,
            )
        )
    return by_c


def merge_exceptions(
    evidence_by_criterion: dict[str, list[CriterionEvidence]],
    exceptions: dict[str, list[CriterionEvidence]],
) -> dict[str, list[CriterionEvidence]]:
    if not exceptions:
        return evidence_by_criterion
    merged = {k: list(v) for k, v in evidence_by_criterion.items()}
    for cid, evs in exceptions.items():
        merged.setdefault(cid, []).extend(evs)
    return merged


def exceptions_document(root: Path) -> dict[str, Any]:
    """Summary for evidence.json (no secrets)."""
    loaded = load_exceptions(root)
    return {
        "path": EXCEPTIONS_REL,
        "present": (root / EXCEPTIONS_REL).is_file(),
        "criterion_ids": sorted(loaded.keys()),
    }