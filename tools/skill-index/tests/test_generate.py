"""Rust es el generador canonico; el shim no puede divergir de el."""

from __future__ import annotations

import hashlib
import importlib.util
import json
from pathlib import Path
from typing import Any

import pytest

GEN = Path(__file__).resolve().parents[1] / "generate.py"
ROOT = Path(__file__).resolve().parents[3]

SKILL = """---
name: {name}
description: Fixture skill for the index. Use when testing. Not for production.
license: MIT
metadata:
  author: Soluciones-Alexendros
  version: "1.2.3"
  domain: role
  type: atomic
  language: en
  keywords:
    - {name}
compatibility: grok-build, claude-code, codex, opencode
---
# {name}
"""


def load() -> Any:
    spec = importlib.util.spec_from_file_location("skill_index_generate", GEN)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def require_binary(mod: Any) -> Path:
    binary = mod.resolve_binary(ROOT)
    if binary is None:
        pytest.skip("not_run: no mr binary (compila runtime/ o define MR_BIN)")
    return binary


def sha256(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def fixture(root: Path, version: str = "12.3.4") -> None:
    root.mkdir(parents=True, exist_ok=True)
    (root / "package.json").write_text(json.dumps({"name": "x", "version": version}), encoding="utf-8")
    for name in ("role-a", "role-b"):
        skill = root / "skills" / name
        skill.mkdir(parents=True)
        (skill / "SKILL.md").write_text(SKILL.format(name=name), encoding="utf-8")
    for rel in ("README.md", "docs/TAXONOMY.md"):
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("<!-- SKILL-INDEX:START -->\n<!-- SKILL-INDEX:END -->\n", encoding="utf-8")


def native(mod: Any, root: Path, *args: str) -> Any:
    return mod._run_native(root, list(args))


def test_native_index_version_is_package_version() -> None:
    mod = load()
    require_binary(mod)
    package = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
    index = mod.build_index(ROOT)
    assert index["version"] == package["version"]


def test_shim_and_native_emit_identical_index_bytes() -> None:
    mod = load()
    require_binary(mod)
    native_bytes = native(mod, ROOT, "--print-index").stdout
    shim_bytes = mod.index_json(ROOT)
    assert shim_bytes == native_bytes
    assert sha256(shim_bytes) == sha256(native_bytes)


def test_shim_and_native_write_identical_index_bytes(tmp_path: Path) -> None:
    mod = load()
    require_binary(mod)
    first = tmp_path / "native"
    second = tmp_path / "shim"
    fixture(first)
    fixture(second)
    assert native(mod, first, "--write-index").returncode == 0
    mod.write_index(second)
    native_bytes = (first / "skill-index.json").read_bytes()
    shim_bytes = (second / "skill-index.json").read_bytes()
    assert shim_bytes == native_bytes
    assert sha256(shim_bytes.decode("utf-8")) == sha256(native_bytes.decode("utf-8"))


def test_python_table_renderer_matches_native_table() -> None:
    mod = load()
    require_binary(mod)
    index = mod.build_index(ROOT)
    native_table = native(mod, ROOT, "--print-table").stdout
    assert mod.render_table(index) == native_table


def test_check_index_and_check_existing_agree(tmp_path: Path) -> None:
    mod = load()
    require_binary(mod)
    fixture(tmp_path)
    mod.write_registry(tmp_path)
    assert native(mod, tmp_path, "--sync-docs").returncode == 0
    assert native(mod, tmp_path, "--check-index").returncode == 0
    assert mod.main(["--check-existing", "--root", str(tmp_path)]) == 0

    path = tmp_path / "skill-index.json"
    original = path.read_text(encoding="utf-8")
    path.write_text(original.replace('"version": "12.3.4"', '"version": "0.0.0"'), encoding="utf-8")
    assert native(mod, tmp_path, "--check-index").returncode != 0
    assert mod.main(["--check-existing", "--root", str(tmp_path)]) != 0
    path.write_text(original, encoding="utf-8")


def test_missing_binary_is_not_run(tmp_path: Path, monkeypatch: Any, capsys: Any) -> None:
    mod = load()
    fixture(tmp_path)
    monkeypatch.setattr(mod, "resolve_binary", lambda root=None: None)
    assert mod.main(["--json", "--root", str(tmp_path)]) == mod.NOT_RUN_EXIT
    captured = capsys.readouterr()
    assert "not_run" in captured.err
    assert "no se encontro el binario" in captured.err
    assert not (tmp_path / "skill-index.json").exists()


def test_catalog_has_no_literal_index_version() -> None:
    source = (ROOT / "runtime" / "src" / "catalog.rs").read_text(encoding="utf-8")
    assert '"version": "' not in source, "catalog.rs must read the index version from package.json"
