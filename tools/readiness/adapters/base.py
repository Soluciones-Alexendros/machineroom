"""Adapter contract for offline readiness evidence collection."""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Protocol


@dataclass
class AdapterResult:
    adapter_id: str
    criterion_id: str | None
    status: str  # PASS | FAIL | ERROR | UNKNOWN
    reason: str
    activated: bool
    findings: list[dict[str, Any]] = field(default_factory=list)
    evidence: dict[str, Any] = field(default_factory=dict)
    artifact_present: bool = False


class AdapterSpec(Protocol):
    adapter_id: str
    criterion_id: str | None
    activated: bool
    artifact_globs: tuple[str, ...]

    def artifact_paths(self, root: Path) -> list[Path]:
        """Return existing artifact paths under root (no symlink escape)."""

    def run(self, root: Path, *, offline: bool = True) -> AdapterResult:
        """Collect evidence. Must not touch the network when offline=True."""
