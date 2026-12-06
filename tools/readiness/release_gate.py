"""Release gate checks (F6.2 dry-run): digest, optional SBOM, DoD scores, evidence TTL.

UNKNOWN / skip / missing evidence never map to PASS.
"""

from __future__ import annotations

import hashlib
import json
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any, Literal

GateVerdict = Literal["PASS", "FAIL", "blocked", "not_run", "not_applicable"]


@dataclass
class CheckResult:
    name: str
    verdict: GateVerdict
    detail: str = ""


@dataclass
class ReleaseGateResult:
    dry_run: bool
    overall: GateVerdict
    checks: list[CheckResult] = field(default_factory=list)
    reasons: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "dry_run": self.dry_run,
            "overall": self.overall,
            "checks": [{"name": c.name, "verdict": c.verdict, "detail": c.detail} for c in self.checks],
            "reasons": list(self.reasons),
        }


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def _parse_iso(ts: str) -> datetime | None:
    text = ts.strip()
    if text.endswith("Z"):
        text = text[:-1] + "+00:00"
    try:
        dt = datetime.fromisoformat(text)
    except ValueError:
        return None
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def _load_json(path: Path) -> dict[str, Any] | None:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None
    return data if isinstance(data, dict) else None


def verify_artifact_digest(
    artifact: Path,
    *,
    expected_sha256: str | None,
) -> CheckResult:
    if not artifact.is_file():
        return CheckResult("artifact_digest", "FAIL", f"artifact missing: {artifact}")
    digest = sha256_file(artifact)
    if not expected_sha256:
        return CheckResult(
            "artifact_digest",
            "blocked",
            f"artifact present sha256={digest}; expected digest not provided (dry-run cannot PASS)",
        )
    expected = expected_sha256.lower().removeprefix("sha256:")
    if digest.lower() != expected.lower():
        return CheckResult(
            "artifact_digest",
            "FAIL",
            f"digest mismatch: got={digest} expected={expected}",
        )
    return CheckResult("artifact_digest", "PASS", f"sha256={digest}")


def verify_sbom(sbom_path: Path | None) -> CheckResult:
    if sbom_path is None:
        return CheckResult(
            "sbom",
            "not_applicable",
            "no --sbom path given (optional check skipped; not a PASS)",
        )
    if not sbom_path.is_file():
        return CheckResult("sbom", "FAIL", f"SBOM missing: {sbom_path}")
    data = _load_json(sbom_path)
    if data is None:
        return CheckResult("sbom", "FAIL", f"SBOM not valid JSON: {sbom_path}")
    # CycloneDX: bomFormat / specVersion; SPDX JSON: spdxVersion
    bom_format = str(data.get("bomFormat") or "")
    spec = str(data.get("specVersion") or data.get("spdxVersion") or "")
    if bom_format.upper() == "CYCLONEDX" or spec.startswith("1.") or "spdxVersion" in data:
        return CheckResult("sbom", "PASS", f"recognized SBOM format bomFormat={bom_format!r} spec={spec!r}")
    return CheckResult(
        "sbom",
        "blocked",
        "JSON present but CycloneDX/SPDX markers not recognized (not PASS)",
    )


def verify_dod_scores(readiness_json: Path | None) -> CheckResult:
    if readiness_json is None:
        return CheckResult("dod_scores", "not_run", "readiness.json path not provided")
    if not readiness_json.is_file():
        return CheckResult("dod_scores", "FAIL", f"readiness.json missing: {readiness_json}")
    data = _load_json(readiness_json)
    if data is None:
        return CheckResult("dod_scores", "FAIL", "readiness.json not valid JSON")
    valid = data.get("valid")
    blocking = data.get("blocking_failures") or data.get("blocking") or []
    scores = data.get("scores") if isinstance(data.get("scores"), dict) else {}
    if valid is not True:
        return CheckResult(
            "dod_scores",
            "FAIL",
            f"readiness.valid={valid!r} scores={scores} blocking={blocking}",
        )
    if blocking:
        return CheckResult("dod_scores", "FAIL", f"blocking_failures present: {blocking}")
    return CheckResult("dod_scores", "PASS", f"valid=true scores={scores}")


def verify_evidence_ttl(
    evidence_json: Path | None,
    *,
    max_age: timedelta,
    now: datetime | None = None,
) -> CheckResult:
    if evidence_json is None:
        return CheckResult("evidence_ttl", "not_run", "evidence.json path not provided")
    if not evidence_json.is_file():
        return CheckResult("evidence_ttl", "FAIL", f"evidence.json missing: {evidence_json}")
    data = _load_json(evidence_json)
    if data is None:
        return CheckResult("evidence_ttl", "FAIL", "evidence.json not valid JSON")
    observed = data.get("observed_at") or data.get("generated_at") or data.get("timestamp")
    if not observed or not isinstance(observed, str):
        return CheckResult(
            "evidence_ttl",
            "blocked",
            "no observed_at/generated_at/timestamp in evidence (cannot prove freshness)",
        )
    dt = _parse_iso(observed)
    if dt is None:
        return CheckResult("evidence_ttl", "FAIL", f"unparseable timestamp: {observed!r}")
    now_utc = now or datetime.now(UTC)
    age = now_utc - dt
    if age > max_age:
        return CheckResult(
            "evidence_ttl",
            "FAIL",
            f"evidence expired age={age} max_age={max_age} observed_at={observed}",
        )
    if age < timedelta(0):
        return CheckResult("evidence_ttl", "blocked", f"evidence timestamp in the future: {observed}")
    return CheckResult("evidence_ttl", "PASS", f"age={age} max_age={max_age}")


def _aggregate(checks: list[CheckResult]) -> GateVerdict:
    """PASS only if every applicable check is PASS; never promote skip/blocked/not_run."""
    if any(c.verdict == "FAIL" for c in checks):
        return "FAIL"
    if any(c.verdict in {"blocked", "not_run"} for c in checks):
        # Prefer blocked when present
        if any(c.verdict == "blocked" for c in checks):
            return "blocked"
        return "not_run"
    applicable = [c for c in checks if c.verdict != "not_applicable"]
    if not applicable:
        return "not_applicable"
    if all(c.verdict == "PASS" for c in applicable):
        return "PASS"
    return "blocked"


def run_release_gate(  # noqa: PLR0913 — explicit gate inputs; no kwargs bag
    *,
    artifact: Path,
    expected_sha256: str | None = None,
    sbom: Path | None = None,
    readiness_json: Path | None = None,
    evidence_json: Path | None = None,
    max_age_hours: float = 168.0,
    dry_run: bool = True,
    now: datetime | None = None,
) -> ReleaseGateResult:
    checks = [
        verify_artifact_digest(artifact, expected_sha256=expected_sha256),
        verify_sbom(sbom),
        verify_dod_scores(readiness_json),
        verify_evidence_ttl(
            evidence_json,
            max_age=timedelta(hours=max_age_hours),
            now=now,
        ),
    ]
    overall = _aggregate(checks)
    reasons = [f"{c.name}:{c.verdict}" + (f" — {c.detail}" if c.detail else "") for c in checks]
    # Dry-run documents intent; overall still reflects checks (never invent PASS).
    return ReleaseGateResult(dry_run=dry_run, overall=overall, checks=checks, reasons=reasons)
