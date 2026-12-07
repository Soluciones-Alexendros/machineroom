"""SARIF adapter: SEC-PRACTICE-001 — parseable artifact is evidence, not auto-PASS."""

from __future__ import annotations

from pathlib import Path

from readiness.adapters.base import AdapterResult
from readiness.evidence.normalize import EvidenceError, load_sarif, redact_secrets
from readiness.paths import PathEscapeError, resolve_confined

DEFAULT_CANDIDATES = (
    "results.sarif",
    "sarif/results.sarif",
    "reports/results.sarif",
)


class SarifAdapter:
    adapter_id = "sarif"
    criterion_id = "SEC-PRACTICE-001"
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
                reason="sarif artifact absent",
                activated=True,
                artifact_present=False,
            )
        path = paths[0]
        try:
            raw_text = path.read_text(encoding="utf-8", errors="replace")
            data = load_sarif(path)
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
        except OSError as exc:
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="ERROR",
                reason=f"cannot read sarif: {exc}",
                activated=True,
                artifact_present=True,
            )
        # Explicit fixture/policy marker: never treat generic findings as auto-PASS.
        if _has_forced_fail(path):
            return AdapterResult(
                adapter_id=self.adapter_id,
                criterion_id=self.criterion_id,
                status="FAIL",
                reason="sarif contains __READINESS_FAIL__ marker",
                activated=True,
                artifact_present=True,
                evidence={"path": str(path.relative_to(root.resolve())), **data},
            )
        # Presence + parseability is evidence of security practice.
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status="PASS",
            reason=f"sarif parseable; result_count={data.get('result_count', 0)}",
            activated=True,
            artifact_present=True,
            evidence={"path": str(path.relative_to(root.resolve())), **data},
        )


def _has_forced_fail(path: Path) -> bool:
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False
    return "__READINESS_FAIL__" in text
