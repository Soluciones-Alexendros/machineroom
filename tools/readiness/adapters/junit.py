"""JUnit adapter: TEST-UNIT-001 from local XML fixtures/artifacts."""

from __future__ import annotations

from pathlib import Path

from readiness.adapters.base import AdapterResult
from readiness.evidence.normalize import EvidenceError, load_junit, redact_secrets
from readiness.paths import PathEscapeError, resolve_confined

DEFAULT_CANDIDATES = (
    "junit.xml",
    "test-results/junit.xml",
    "reports/junit.xml",
)


class JUnitAdapter:
    adapter_id = "junit"
    criterion_id = "TEST-UNIT-001"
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
                reason="junit artifact absent",
                activated=True,
                artifact_present=False,
            )
        path = paths[0]
        try:
            raw_text = path.read_text(encoding="utf-8", errors="replace")
            data = load_junit(path)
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
                reason=f"cannot read junit: {exc}",
                activated=True,
                artifact_present=True,
            )
        status = "PASS" if data.get("passed") else "FAIL"
        reason = (
            "all tests passed" if status == "PASS" else f"failures={data.get('failures')} errors={data.get('errors')}"
        )
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status=status,
            reason=reason,
            activated=True,
            artifact_present=True,
            evidence={"path": str(path.relative_to(root.resolve())), **data},
        )
