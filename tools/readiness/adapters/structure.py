"""Structure adapter: REPO-STRUCT-001 from scan_repo markers."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from readiness.adapters.base import AdapterResult
from readiness.evidence.normalize import redact_secrets
from readiness.host_rules import agents_compliant, is_canon_host
from readiness.paths import PathEscapeError, resolve_confined
from readiness.scan_bridge import load_scan_repo

# Optional override artifact for ERROR fixtures (invalid JSON / injected secrets).
OVERRIDE_REL = "structure-report.json"


class StructureAdapter:
    adapter_id = "structure"
    criterion_id = "REPO-STRUCT-001"
    activated = True
    artifact_globs: tuple[str, ...] = (OVERRIDE_REL,)

    def artifact_paths(self, root: Path) -> list[Path]:
        candidate = root / OVERRIDE_REL
        if not candidate.exists():
            return []
        try:
            return [resolve_confined(candidate, root)]
        except PathEscapeError:
            return []

    def run(self, root: Path, *, offline: bool = True) -> AdapterResult:
        del offline  # structure is always local filesystem
        override = self.artifact_paths(root)
        if override:
            return self._from_override(root, override[0])
        try:
            report = load_scan_repo().scan(str(root))
        except Exception as exc:  # noqa: BLE001  # surface scan failures as ERROR
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=redact_secrets(f"scan_repo failed: {exc}"),
                activated=True,
                artifact_present=False,
            )
        if report.get("error"):
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=str(report["error"]),
                activated=True,
                evidence={"scan": _safe_scan_summary(report)},
            )
        standard = report.get("ficheros_estandar") or {}
        has_readme = bool(standard.get("readme"))
        has_ci = bool(report.get("ci_detectado"))
        host = is_canon_host(root)
        host_agents = agents_compliant(root) if host else None
        evidence = {
            "readme": has_readme,
            "ci_detectado": list(report.get("ci_detectado") or []),
            "ficheros_estandar": dict(standard),
            "host": host,
            "host_agents": host_agents,
        }
        if has_readme and has_ci and (not host or host_agents):
            reason = (
                "README, CI and host AGENTS compliance present"
                if host
                else "README and CI present"
            )
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="PASS",
                reason=reason,
                activated=True,
                artifact_present=True,
                evidence=evidence,
            )
        missing = []
        if not has_readme:
            missing.append("readme")
        if not has_ci:
            missing.append("ci")
        if host and not host_agents:
            missing.append("agents")
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status="FAIL",
            reason=f"missing: {', '.join(missing)}",
            activated=True,
            artifact_present=has_readme or has_ci,
            evidence=evidence,
        )

    def _from_override(self, root: Path, path: Path) -> AdapterResult:
        try:
            raw = path.read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=redact_secrets(f"cannot read structure-report: {exc}"),
                activated=True,
                artifact_present=True,
            )
        try:
            data = json.loads(raw)
        except json.JSONDecodeError as exc:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=redact_secrets(f"invalid structure-report json: {exc}"),
                activated=True,
                artifact_present=True,
                evidence={"raw_redacted": redact_secrets(raw[:500])},
            )
        if not isinstance(data, dict) or "readme" not in data or "ci" not in data:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason="structure-report missing readme/ci fields",
                activated=True,
                artifact_present=True,
                evidence={"raw_redacted": redact_secrets(raw[:500])},
            )
        has_readme = bool(data.get("readme"))
        has_ci = bool(data.get("ci"))
        if has_readme and has_ci:
            status, reason = "PASS", "README and CI present (override)"
        else:
            status, reason = "FAIL", "missing readme and/or ci (override)"
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status=status,
            reason=reason,
            activated=True,
            artifact_present=True,
            evidence={"path": OVERRIDE_REL, "readme": has_readme, "ci": has_ci},
        )


def _safe_scan_summary(report: dict[str, Any]) -> dict[str, Any]:
    return {
        "ficheros_estandar": dict(report.get("ficheros_estandar") or {}),
        "ci_detectado": list(report.get("ci_detectado") or []),
        "error": report.get("error"),
    }
