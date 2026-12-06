"""Evidence / finding normalization, schema checks, and secret redaction."""

from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path
from typing import Any

from defusedxml.ElementTree import ParseError, parse
from jsonschema import Draft202012Validator

ROOT = Path(__file__).resolve().parents[3]
SCHEMAS = ROOT / "config" / "readiness" / "schemas"

SECRET_PATTERNS = (
    re.compile(r"(?i)(password|passwd|secret|token)\s*[=:]\s*\S+"),
    re.compile(r"\bghp_[A-Za-z0-9]{20,}\b"),
    re.compile(r"\bgho_[A-Za-z0-9]{20,}\b"),
    re.compile(r"\bsk-[A-Za-z0-9]{20,}\b"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
)


class EvidenceError(ValueError):
    """Malformed or unsafe evidence."""


def redact_secrets(text: str) -> str:
    out = text
    for pattern in SECRET_PATTERNS:
        out = pattern.sub("[REDACTED]", out)
    return out


def _validator(name: str) -> Draft202012Validator:
    return Draft202012Validator(json.loads((SCHEMAS / name).read_text(encoding="utf-8")))


def validate_result(doc: dict[str, Any]) -> None:
    _validator("result.schema.json").validate(doc)


def validate_finding(doc: dict[str, Any]) -> None:
    _validator("finding.schema.json").validate(doc)


def fingerprint(*parts: str) -> str:
    blob = "|".join(parts).encode()
    return hashlib.sha256(blob).hexdigest()[:32]


def load_junit(path: Path) -> dict[str, Any]:
    try:
        root = parse(path).getroot()
    except ParseError as exc:
        raise EvidenceError(f"invalid junit xml: {exc}") from exc
    suites = root.findall(".//testsuite") or ([root] if root.tag == "testsuite" else [])
    if not suites:
        raise EvidenceError("junit: no testsuite")
    failures = sum(int(s.attrib.get("failures", 0)) for s in suites)
    errors = sum(int(s.attrib.get("errors", 0)) for s in suites)
    tests = sum(int(s.attrib.get("tests", 0)) for s in suites)
    return {
        "format": "junit",
        "tests": tests,
        "failures": failures,
        "errors": errors,
        "passed": failures == 0 and errors == 0 and tests > 0,
    }


def load_sarif(path: Path) -> dict[str, Any]:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise EvidenceError(f"invalid sarif json: {exc}") from exc
    if not isinstance(data, dict) or "runs" not in data:
        raise EvidenceError("sarif: missing runs")
    findings = 0
    for run in data.get("runs") or []:
        findings += len(run.get("results") or [])
    return {"format": "sarif", "result_count": findings, "schema_ok": True}


def load_cyclonedx(path: Path) -> dict[str, Any]:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise EvidenceError(f"invalid cyclonedx json: {exc}") from exc
    if not isinstance(data, dict):
        raise EvidenceError("cyclonedx: root must be object")
    bom_format = data.get("bomFormat") or data.get("bom_format")
    if bom_format != "CycloneDX":
        raise EvidenceError("cyclonedx: bomFormat must be CycloneDX")
    components = data.get("components") or []
    if not isinstance(components, list):
        raise EvidenceError("cyclonedx: components must be array")
    return {"format": "cyclonedx", "component_count": len(components), "schema_ok": True}


def make_finding(  # noqa: PLR0913  # public API: keyword-only finding fields
    *,
    criterion_id: str,
    severity: str,
    status: str,
    kind: str,
    summary: str,
    evidence_ids: list[str] | None = None,
    location: str | None = None,
    tool: str | None = None,
    proposal: str | None = None,
    acceptance_test: str | None = None,
) -> dict[str, Any]:
    if kind not in {"demonstrated", "hypothesis"}:
        raise EvidenceError(f"invalid finding kind: {kind}")
    fp = fingerprint(criterion_id, severity, status, location or "", summary)
    doc = {
        "schema_version": 1,
        "finding_id": f"F-{fp[:12]}",
        "criterion_id": criterion_id,
        "severity": severity,
        "status": status,
        "kind": kind,
        "fingerprint": fp,
        "evidence_ids": evidence_ids or [],
        "summary": redact_secrets(summary),
        "location": location,
        "tool": tool,
        "proposal": proposal,
        "acceptance_test": acceptance_test,
    }
    validate_finding(doc)
    return doc
