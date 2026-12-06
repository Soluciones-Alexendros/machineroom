"""Execution-plan discovery from a repo tree (offline, reuses scan_repo)."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from readiness.adapters import ALL_ADAPTERS
from readiness.scan_bridge import load_scan_repo

# Inventory profile keys (13 repos) — synthetic fixtures must cover each.
INVENTORY_PROFILES = (
    "afiladocs-web-pnpm",
    "protonsuite-node-mcp",
    "atlaps-web-monorepo",
    "graficasnasve-web",
    "zedazo-rust-workspace",
    "frontvalencia-web-cms",
    "ilutex-rust-linux-arch",
    "clienteafirma-java",
    "repo-standard-legado",
    "machineroom-python-skills",
    "vapelog-web",
    "loghub-rust-cli",
    "omnigramatekh-python-linkml",
)


def build_plan(root: Path | str) -> dict[str, Any]:
    """Build a draft execution plan for ``root``.

    Profiles are **draft inference** (same rule as F0.3), not a maintainer contract.
    """
    root_path = Path(root).resolve()
    scan_mod = load_scan_repo()
    scan_report = scan_mod.scan(str(root_path))
    markers = detect_monorepo_markers(root_path)
    profiles = infer_validation_profiles(root_path, scan_report, markers)
    adapters = []
    for adapter in ALL_ADAPTERS:
        paths = adapter.artifact_paths(root_path) if adapter.activated else []
        adapters.append(
            {
                "adapter_id": adapter.adapter_id,
                "activated": adapter.activated,
                "criterion_id": adapter.criterion_id,
                "artifact_present": bool(paths),
                "artifact_paths": [str(p.relative_to(root_path)) for p in paths],
            }
        )
    return {
        "schema_version": 1,
        "root": str(root_path),
        "status": "draft_inference",
        "monorepo_markers": markers,
        "validation_profiles_draft": profiles,
        "scan_summary": {
            "error": scan_report.get("error"),
            "ficheros_estandar": dict(scan_report.get("ficheros_estandar") or {}),
            "ci_detectado": list(scan_report.get("ci_detectado") or []),
            "lenguaje_principal": (scan_report.get("resumen") or {}).get("lenguaje_principal"),
            "total_ficheros": (scan_report.get("resumen") or {}).get("total_ficheros"),
        },
        "adapters": adapters,
        "note": "validation_profiles_draft is inference only; maintainer review required",
    }


def detect_monorepo_markers(root: Path) -> dict[str, bool | int]:
    cargo = root / "Cargo.toml"
    cargo_workspace = False
    if cargo.is_file():
        text = cargo.read_text(encoding="utf-8", errors="replace")
        cargo_workspace = "[workspace]" in text
    # Ignore nested noise under common ignore dirs.
    package_count = sum(1 for p in root.rglob("package.json") if "node_modules" not in p.parts)
    return {
        "pnpm_workspace": (root / "pnpm-workspace.yaml").is_file(),
        "cargo_workspace": cargo_workspace,
        "multiple_package_json": package_count > 1,
        "package_json_count": package_count,
        "has_pom": (root / "pom.xml").is_file() or any(root.rglob("pom.xml")),
        "has_pyproject": (root / "pyproject.toml").is_file(),
        "has_skills": (root / "skills").is_dir(),
        "has_pkgbuild": (root / "PKGBUILD").is_file() or any(root.rglob("PKGBUILD")),
        "has_astro": (root / "astro.config.mjs").is_file() or (root / "astro.config.ts").is_file(),
        "has_linkml": any(root.rglob("*.linkml.yaml"))
        or ((root / "schema").is_dir() and any((root / "schema").rglob("*.yaml"))),
        "has_legado_structure_script": (root / "scripts" / "check-structure.sh").is_file(),
    }


def infer_validation_profiles(
    root: Path,
    scan_report: dict[str, Any],
    markers: dict[str, bool | int],
) -> list[str]:
    """Heuristic draft profiles from markers (never treated as PASS evidence)."""
    del scan_report  # reserved for richer inference later
    profiles: list[str] = ["common"]
    if markers.get("has_pyproject") or (root / "requirements.txt").is_file():
        profiles.append("python")
    if markers.get("pnpm_workspace") or markers.get("multiple_package_json") or (root / "package.json").is_file():
        profiles.append("node")
        if markers.get("pnpm_workspace") or (root / "next.config.js").is_file() or (root / "next.config.mjs").is_file():
            profiles.append("web")
    if markers.get("cargo_workspace") or (root / "Cargo.toml").is_file():
        profiles.append("rust")
    if markers.get("has_pom"):
        profiles.append("java")
    if markers.get("has_skills"):
        profiles.append("skills")
    if markers.get("has_pkgbuild"):
        profiles.append("linux-arch")
    if markers.get("has_astro") and "web" not in profiles:
        profiles.append("web")
    if markers.get("has_linkml"):
        profiles.append("python")  # LinkML stacks are python-shaped in this fleet
    if markers.get("has_legado_structure_script"):
        profiles.append("release")
    # Stable unique order
    seen: set[str] = set()
    ordered: list[str] = []
    for p in profiles:
        if p not in seen:
            seen.add(p)
            ordered.append(p)
    return ordered
