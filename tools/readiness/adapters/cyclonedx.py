"""CycloneDX adapter: inventory evidence + offline license allowlist gate."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

from readiness.adapters.base import AdapterResult
from readiness.evidence.normalize import EvidenceError, load_cyclonedx, redact_secrets
from readiness.paths import PathEscapeError, resolve_confined

ROOT = Path(__file__).resolve().parents[3]
ALLOWLIST = ROOT / "tools" / "validate" / "license_allowlist.txt"
DEFAULT_CANDIDATES = (
    "bom.json",
    "sbom.cdx.json",
    "reports/bom.json",
)


def _load_license_gate() -> Any:
    path = ROOT / "tools" / "validate" / "license_gate.py"
    spec = importlib.util.spec_from_file_location("readiness_license_gate", path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load license_gate from {path}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


class CycloneDxAdapter:
    adapter_id = "cyclonedx"
    criterion_id = None  # inventory/license evidence; not a single criterion PASS alone
    activated = True
    artifact_globs: tuple[str, ...] = DEFAULT_CANDIDATES

    def artifact_paths(self, root: Path) -> list[Path]:
        found: list[Path] = []
        for rel in self.artifact_globs:
            candidate = root / rel
            if not candidate.exists():
                continue
            try:
                found.append(resolve_confined(candidate, root))
            except PathEscapeError:
                continue
        return found

    def run(self, root: Path, *, offline: bool = True) -> AdapterResult:
        del offline
        paths = self.artifact_paths(root)
        if not paths:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="UNKNOWN",
                reason="cyclonedx artifact absent",
                activated=True,
                artifact_present=False,
            )
        path = paths[0]
        try:
            raw_text = path.read_text(encoding="utf-8", errors="replace")
            summary = load_cyclonedx(path)
            sbom = json.loads(path.read_text(encoding="utf-8"))
        except EvidenceError as exc:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=redact_secrets(str(exc)),
                activated=True,
                artifact_present=True,
                evidence={
                    "path": str(path.relative_to(root.resolve())),
                    "raw_redacted": redact_secrets(raw_text[:500]),
                },
            )
        except (OSError, json.JSONDecodeError) as exc:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=redact_secrets(f"cannot read cyclonedx: {exc}"),
                activated=True,
                artifact_present=True,
            )

        gate = _load_license_gate()
        allowlist = gate.load_allowlist(ALLOWLIST)
        errors = gate.evaluate(sbom, allowlist)
        if errors:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="FAIL",
                reason=redact_secrets("; ".join(errors[:5])),
                activated=True,
                artifact_present=True,
                evidence={
                    "path": str(path.relative_to(root.resolve())),
                    **summary,
                    "license_errors": [redact_secrets(e) for e in errors],
                },
            )
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status="PASS",
            reason="cyclonedx parseable; licenses within allowlist",
            activated=True,
            artifact_present=True,
            evidence={"path": str(path.relative_to(root.resolve())), **summary},
        )
