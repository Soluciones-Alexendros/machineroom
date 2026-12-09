"""El índice generado declara la versión del producto, nunca una anterior."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
from typing import Any

GEN = Path(__file__).resolve().parents[1] / "generate.py"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("skill_index_generate", GEN)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def test_product_version_reads_package_json(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / "package.json").write_text('{"name": "x", "version": "10.1.6"}', encoding="utf-8")
    assert mod.product_version(tmp_path) == "10.1.6"


def test_build_index_uses_product_version(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / "package.json").write_text(json.dumps({"name": "x", "version": "12.3.4"}), encoding="utf-8")
    (tmp_path / "skills" / "demo").mkdir(parents=True)
    (tmp_path / "skills" / "demo" / "SKILL.md").write_text(
        "---\nname: demo\ndescription: d\nmetadata:\n  domain: demo\n---\n",
        encoding="utf-8",
    )
    index = mod.build_index(tmp_path)
    assert index["version"] == "12.3.4"


def test_missing_package_json_falls_back(tmp_path: Path) -> None:
    mod = load()
    assert mod.product_version(tmp_path) == mod.FALLBACK_INDEX_VERSION
