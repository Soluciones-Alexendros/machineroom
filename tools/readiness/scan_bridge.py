"""Load skills/project-status/scripts/scan_repo.py without mutating the package path."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path
from types import ModuleType

ROOT = Path(__file__).resolve().parents[2]
SCAN_REPO_PATH = ROOT / "skills" / "project-status" / "scripts" / "scan_repo.py"

_cache: dict[str, ModuleType] = {}


def load_scan_repo() -> ModuleType:
    cached = _cache.get("mod")
    if cached is not None:
        return cached
    if not SCAN_REPO_PATH.is_file():
        raise FileNotFoundError(f"scan_repo not found: {SCAN_REPO_PATH}")
    spec = importlib.util.spec_from_file_location("readiness_scan_repo", SCAN_REPO_PATH)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load scan_repo from {SCAN_REPO_PATH}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    _cache["mod"] = mod
    return mod
