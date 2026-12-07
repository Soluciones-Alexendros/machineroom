"""Host equivalence rules for the canon host (ADR-0024).

Only the repository whose directory name matches ``canon_host`` in
``config/readiness/fleet.yaml`` gets these rules. Consumer repositories keep
the general P1 contract.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import yaml

CONFIG = Path(__file__).resolve().parents[2] / "config" / "readiness"
_COMPLIANCE_MARKERS = (
    "complies with the fleet contract",
    "cumple el contrato de flota",
    "contrato de flota",
)


def canon_host(config_root: Path = CONFIG) -> str | None:
    path = config_root / "fleet.yaml"
    if not path.is_file():
        return None
    data: Any = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    value = data.get("canon_host") if isinstance(data, dict) else None
    return str(value) if value else None


def is_canon_host(root: Path) -> bool:
    host = canon_host()
    return bool(host) and root.resolve().name == host


def agents_compliant(root: Path) -> bool:
    path = root / "AGENTS.md"
    if not path.is_file():
        return False
    text = path.read_text(encoding="utf-8", errors="replace").lower()
    return any(marker in text for marker in _COMPLIANCE_MARKERS)


def reusable_workflows(root: Path) -> list[Path]:
    workflows = root / ".github" / "workflows"
    if not workflows.is_dir():
        return []
    return sorted(workflows.glob("reusable-*.yml"))


def ci_invokes_reusable(root: Path) -> bool:
    ci = root / ".github" / "workflows" / "ci.yml"
    if not ci.is_file():
        return False
    text = ci.read_text(encoding="utf-8", errors="replace")
    return "uses: ./.github/workflows/reusable-" in text
