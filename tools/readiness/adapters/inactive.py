"""Registered but not activated adapters: UNKNOWN/ERROR, never PASS by absence."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from readiness.adapters.base import AdapterResult


@dataclass(frozen=True)
class InactiveAdapter:
    adapter_id: str
    reason: str
    criterion_id: str | None = None
    activated: bool = False
    artifact_globs: tuple[str, ...] = ()

    def artifact_paths(self, root: Path) -> list[Path]:
        del root
        return []

    def run(self, root: Path, *, offline: bool = True) -> AdapterResult:
        del root, offline
        return AdapterResult(
            adapter_id=self.adapter_id,
            criterion_id=self.criterion_id,
            status="UNKNOWN",
            reason=self.reason,
            activated=False,
            artifact_present=False,
        )


INACTIVE_ADAPTERS: tuple[InactiveAdapter, ...] = (
    InactiveAdapter("scorecard", "binary or API absent; Scorecard not activated in F2"),
    InactiveAdapter("trivy", "Trivy/OSV binary absent; not activated in F2"),
    InactiveAdapter("osv", "OSV scanner absent; not activated in F2"),
    InactiveAdapter("nextest", "cargo-nextest binary absent; not activated in F2"),
    InactiveAdapter("playwright", "Playwright binary/browser absent; not activated in F2"),
    InactiveAdapter("maven", "Maven/Java suite not executed in F2 offline scope"),
    InactiveAdapter("mcp", "MCP inspector/runtime absent; not activated in F2"),
    InactiveAdapter("linkml", "LinkML toolchain absent; not activated in F2"),
    InactiveAdapter("linux-arch", "Arch/Omarchy VM absent; not activated in F2"),
    InactiveAdapter("debian", "Debian/Ubuntu VM absent; not activated in F2"),
)
