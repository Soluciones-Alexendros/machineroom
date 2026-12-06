"""Deduplicate readiness findings and reuse normalize fingerprints.

Dedup key (spec section 4): criterion_id + normalized location + cause signature
(+ optional vulnerability aliases on input). Distinct CVE/alias sets never
merge by package/location alone. All source evidence_ids are preserved.
Outputs are schema-valid findings (no extra properties).
"""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Sequence
from typing import Any

from readiness.evidence.normalize import fingerprint, make_finding, validate_finding

STATUS_RANK = {"FAIL": 0, "ERROR": 1, "UNKNOWN": 2, "PASS": 3, "N/A": 4}
KIND_RANK = {"demonstrated": 0, "hypothesis": 1}


def normalize_location(location: str | None) -> str:
    """Normalize path-like locations for stable grouping."""
    if location is None:
        return ""
    text = location.strip().replace("\\", "/")
    while "//" in text:
        text = text.replace("//", "/")
    if text.startswith("./"):
        text = text[2:]
    return text.rstrip("/")


def _cause_signature(finding: Mapping[str, Any]) -> str:
    """Stable cause key: proposal if present, else summary."""
    proposal = finding.get("proposal")
    if isinstance(proposal, str) and proposal.strip():
        return proposal.strip()
    summary = finding.get("summary")
    return summary.strip() if isinstance(summary, str) else ""


def _alias_set(finding: Mapping[str, Any]) -> frozenset[str]:
    raw = finding.get("aliases") or finding.get("vulnerability_aliases") or []
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)):
        return frozenset()
    return frozenset(str(item).strip() for item in raw if str(item).strip())


def dedup_key(finding: Mapping[str, Any]) -> str:
    """Key used to merge duplicate findings (not the public schema fingerprint)."""
    criterion = str(finding.get("criterion_id") or "")
    loc = finding.get("location")
    location = normalize_location(loc if isinstance(loc, str) else None)
    cause = _cause_signature(finding)
    aliases = _alias_set(finding)
    alias_part = ",".join(sorted(aliases)) if aliases else ""
    return fingerprint(criterion, location, cause, alias_part)


def ensure_fingerprint(finding: Mapping[str, Any]) -> str:
    """Return existing fingerprint or recompute with normalize.fingerprint."""
    existing = finding.get("fingerprint")
    if isinstance(existing, str) and len(existing) >= 8:
        return existing
    criterion = str(finding.get("criterion_id") or "")
    severity = str(finding.get("severity") or "")
    status = str(finding.get("status") or "")
    loc = finding.get("location")
    location = loc if isinstance(loc, str) else ""
    summary = str(finding.get("summary") or "")
    return fingerprint(criterion, severity, status, location or "", summary)


def link_finding(
    finding: Mapping[str, Any],
    *,
    criterion_id: str | None = None,
    evidence_ids: Sequence[str] | None = None,
    location: str | None = None,
) -> dict[str, Any]:
    """Attach criterion / evidence / location and refresh fingerprint via make_finding."""
    summary = str(finding.get("summary") or "")
    if not summary:
        raise ValueError("finding requires summary to link")

    if location is not None:
        resolved_location: str | None = normalize_location(location) or None
    else:
        loc = finding.get("location")
        resolved_location = normalize_location(loc) if isinstance(loc, str) else None

    return make_finding(
        criterion_id=criterion_id or str(finding.get("criterion_id") or ""),
        severity=str(finding.get("severity") or "R2"),
        status=str(finding.get("status") or "UNKNOWN"),
        kind=str(finding.get("kind") or "hypothesis"),
        summary=summary,
        evidence_ids=list(evidence_ids)
        if evidence_ids is not None
        else list(finding.get("evidence_ids") or []),
        location=resolved_location,
        tool=finding.get("tool") if isinstance(finding.get("tool"), (str, type(None))) else None,
        proposal=finding.get("proposal")
        if isinstance(finding.get("proposal"), (str, type(None)))
        else None,
        acceptance_test=finding.get("acceptance_test")
        if isinstance(finding.get("acceptance_test"), (str, type(None)))
        else None,
    )


def _merge_ids(groups: Iterable[Sequence[str]]) -> list[str]:
    seen: set[str] = set()
    out: list[str] = []
    for group in groups:
        for item in group:
            if item and item not in seen:
                seen.add(item)
                out.append(item)
    return out


def _pick_status(statuses: Iterable[str]) -> str:
    return min(statuses, key=lambda s: STATUS_RANK.get(s, 99))


def _pick_kind(kinds: Iterable[str]) -> str:
    return min(kinds, key=lambda k: KIND_RANK.get(k, 99))


def _merge_group(items: list[dict[str, Any]]) -> dict[str, Any]:
    """Merge findings that share a dedup key; keep schema-valid shape."""
    primary = items[0]
    for item in items[1:]:
        a_primary = _alias_set(primary)
        a_item = _alias_set(item)
        if a_primary and a_item and a_primary != a_item:
            raise ValueError("refusing to merge findings with distinct vulnerability aliases")

    status = _pick_status(str(i.get("status") or "UNKNOWN") for i in items)
    kind = _pick_kind(str(i.get("kind") or "hypothesis") for i in items)
    preferred = next((i for i in items if i.get("kind") == kind), primary)
    evidence_ids = _merge_ids(list(i.get("evidence_ids") or []) for i in items)
    loc = preferred.get("location")
    location = normalize_location(loc) if isinstance(loc, str) else None
    tools = [i.get("tool") for i in items if isinstance(i.get("tool"), str) and i.get("tool")]
    tool = tools[0] if tools else preferred.get("tool")

    merged = make_finding(
        criterion_id=str(preferred.get("criterion_id") or ""),
        severity=str(preferred.get("severity") or "R2"),
        status=status,
        kind=kind,
        summary=str(preferred.get("summary") or ""),
        evidence_ids=evidence_ids,
        location=location or None,
        tool=tool if isinstance(tool, str) else None,
        proposal=preferred.get("proposal") if isinstance(preferred.get("proposal"), str) else None,
        acceptance_test=preferred.get("acceptance_test")
        if isinstance(preferred.get("acceptance_test"), str)
        else None,
    )
    validate_finding(merged)
    return merged


def deduplicate_findings(findings: Sequence[Mapping[str, Any]]) -> list[dict[str, Any]]:
    """Deduplicate findings; stable order by first occurrence of each dedup key."""
    buckets: dict[str, list[dict[str, Any]]] = {}
    order: list[str] = []
    for raw in findings:
        item = dict(raw)
        if not item.get("fingerprint"):
            item["fingerprint"] = ensure_fingerprint(item)
        key = dedup_key(item)
        if key not in buckets:
            buckets[key] = []
            order.append(key)
        buckets[key].append(item)

    return [_merge_group(buckets[key]) for key in order]
