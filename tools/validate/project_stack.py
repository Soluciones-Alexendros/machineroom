#!/usr/bin/env python3
"""Comprueba que el stack declarado en project.yaml coincide
con los lenguajes y gestores de paquetes que existen en el árbol.

Productos: ``.machineroom/project.yaml``. Canon fuente: ``config/project.yaml``.

Reglas:
* Todo lenguaje detectado por artefactos (Cargo.toml, *.py, *.md, package.json
  con TypeScript, …) debe estar declarado en ``stack.languages``.
* Todo lenguaje declarado debe tener artefactos detectables (no se permite
  declarar un stack que el repo no demuestra).
* Lo mismo para ``stack.package_managers`` (npm/pip/cargo/pnpm/yarn/go/composer/bundler).

Uso: python3 tools/validate/project_stack.py [--root DIR]
Exit 0 si cumple; 1 si hay fallos.
"""

from __future__ import annotations

import sys
from pathlib import Path

import yaml

_CANON_MARKERS = (
    Path("skills") / "registry.yaml",
    Path("runtime") / "Cargo.toml",
    Path("tools") / "workspace-router" / "run.py",
)

ROOT = Path(sys.argv[sys.argv.index("--root") + 1]) if "--root" in sys.argv else Path(__file__).resolve().parents[2]
SKIP_DIRS = {".git", "node_modules", "target", ".venv", "venv", "__pycache__", "dist", "build"}
ERRORS: list[str] = []


def err(msg: str) -> None:
    ERRORS.append(msg)


def _iter_files(root: Path, suffix: str) -> list[Path]:
    out: list[Path] = []
    for path in root.rglob(f"*{suffix}"):
        if not path.is_file():
            continue
        if any(part in SKIP_DIRS for part in path.relative_to(root).parts):
            continue
        out.append(path)
    return out


def detect_languages(root: Path) -> set[str]:
    detected: set[str] = set()
    if _iter_files(root, ".rs"):
        detected.add("rust")
    if _iter_files(root, ".py"):
        detected.add("python")
    if _iter_files(root, ".md"):
        detected.add("markdown")
    if _iter_files(root, ".ts") or _iter_files(root, ".tsx"):
        detected.add("typescript")
    if _iter_files(root, ".go"):
        detected.add("go")
    if _iter_files(root, ".java"):
        detected.add("java")
    return detected


def detect_package_managers(root: Path) -> set[str]:
    detected: set[str] = set()
    if (root / "package.json").is_file():
        detected.add("npm")
    if any((root / name).is_file() for name in ("pnpm-lock.yaml", "pnpm-workspace.yaml")):
        detected.add("pnpm")
    if (root / "yarn.lock").is_file():
        detected.add("yarn")
    if any(
        (root / name).is_file() for name in ("pyproject.toml", "requirements.txt", "setup.py", "tools/pyproject.toml")
    ):
        detected.add("pip")
    if (root / "Cargo.toml").is_file() or (root / "runtime" / "Cargo.toml").is_file():
        detected.add("cargo")
    if (root / "go.mod").is_file():
        detected.add("go")
    if (root / "composer.json").is_file():
        detected.add("composer")
    if (root / "Gemfile").is_file():
        detected.add("bundler")
    return detected


def _sequence(value: object) -> list[str]:
    if not isinstance(value, list):
        return []
    return [str(item).strip().lower() for item in value if str(item).strip()]


def project_file(root: Path) -> Path:
    if all((root / marker).is_file() for marker in _CANON_MARKERS):
        return root / "config" / "project.yaml"
    return root / ".machineroom" / "project.yaml"


def _check(root: Path) -> None:
    project = project_file(root)
    if not project.is_file():
        err(f"falta {project.relative_to(root).as_posix()}")
        return
    try:
        data = yaml.safe_load(project.read_text(encoding="utf-8")) or {}
    except yaml.YAMLError as exc:
        err(f"project.yaml: YAML inválido: {exc}")
        return
    stack = data.get("stack") if isinstance(data, dict) else None
    if not isinstance(stack, dict):
        err("project.yaml: falta el bloque stack")
        return
    declared_langs = set(_sequence(stack.get("languages")))
    declared_pm = set(_sequence(stack.get("package_managers")))

    detected_langs = detect_languages(root)
    detected_pm = detect_package_managers(root)

    for lang in sorted(detected_langs - declared_langs):
        err(f"lenguaje detectado sin declarar en stack.languages: {lang}")
    for lang in sorted(declared_langs - detected_langs):
        err(f"lenguaje declarado sin artefactos en el repo: {lang}")
    for pm in sorted(detected_pm - declared_pm):
        err(f"gestor de paquetes detectado sin declarar en stack.package_managers: {pm}")
    for pm in sorted(declared_pm - detected_pm):
        err(f"gestor declarado sin manifiesto en el repo: {pm}")


def run(root: Path) -> int:
    ERRORS.clear()
    _check(root)
    print(f"errores: {len(ERRORS)}")
    for e in ERRORS:
        print("FAIL", e)
    print("PROJECT-STACK:", "OK" if not ERRORS else "CON-FALLOS")
    return 1 if ERRORS else 0


def main() -> int:
    return run(ROOT)


if __name__ == "__main__":
    sys.exit(main())
