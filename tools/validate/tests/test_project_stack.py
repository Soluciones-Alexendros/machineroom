"""Tests de tools/validate/project_stack.py."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from typing import Any

STACK = Path(__file__).resolve().parents[1] / "project_stack.py"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("project_stack_test", STACK)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _project(root: Path, languages: list[str], managers: list[str]) -> None:
    path = root / ".machineroom" / "project.yaml"
    path.parent.mkdir(parents=True, exist_ok=True)
    langs = ", ".join(languages)
    pms = ", ".join(managers)
    path.write_text(
        f"stack:\n  languages: [{langs}]\n  package_managers: [{pms}]\n",
        encoding="utf-8",
    )


def test_declared_stack_matches_code(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools" / "a.py").write_text("x = 1\n", encoding="utf-8")
    (tmp_path / "pyproject.toml").write_text("[project]\nname='x'\n", encoding="utf-8")
    (tmp_path / "README.md").write_text("# x\n", encoding="utf-8")
    _project(tmp_path, ["python", "markdown"], ["pip"])
    assert mod.run(tmp_path) == 0


def test_undeclared_language_fails(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / "runtime").mkdir()
    (tmp_path / "runtime" / "a.rs").write_text("fn main() {}\n", encoding="utf-8")
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools" / "a.py").write_text("x = 1\n", encoding="utf-8")
    _project(tmp_path, ["python"], ["pip"])
    assert mod.run(tmp_path) == 1
    assert any("rust" in e for e in mod.ERRORS)


def test_declared_without_artifacts_fails(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools" / "a.py").write_text("x = 1\n", encoding="utf-8")
    _project(tmp_path, ["python", "rust"], ["pip", "cargo"])
    assert mod.run(tmp_path) == 1
    assert any("sin artefactos" in e for e in mod.ERRORS)


def test_canon_reads_config_project_yaml(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / "skills").mkdir()
    (tmp_path / "skills" / "registry.yaml").write_text("skills: []\n", encoding="utf-8")
    (tmp_path / "runtime").mkdir()
    (tmp_path / "runtime" / "Cargo.toml").write_text("[package]\nname='x'\n", encoding="utf-8")
    (tmp_path / "runtime" / "a.rs").write_text("fn main() {}\n", encoding="utf-8")
    (tmp_path / "tools" / "workspace-router").mkdir(parents=True)
    (tmp_path / "tools" / "workspace-router" / "run.py").write_text("#\n", encoding="utf-8")
    (tmp_path / "tools" / "a.py").write_text("x = 1\n", encoding="utf-8")
    (tmp_path / "README.md").write_text("# x\n", encoding="utf-8")
    (tmp_path / "package.json").write_text("{}\n", encoding="utf-8")
    (tmp_path / "tools" / "pyproject.toml").write_text("[project]\nname='x'\n", encoding="utf-8")
    (tmp_path / "config").mkdir()
    (tmp_path / "config" / "project.yaml").write_text(
        "stack:\n  languages: [python, rust, markdown]\n  package_managers: [npm, pip, cargo]\n",
        encoding="utf-8",
    )
    assert mod.run(tmp_path) == 0
    assert not (tmp_path / ".machineroom").exists()


def test_undeclared_package_manager_fails(tmp_path: Path) -> None:
    mod = load()
    (tmp_path / "tools").mkdir()
    (tmp_path / "tools" / "a.py").write_text("x = 1\n", encoding="utf-8")
    (tmp_path / "package.json").write_text("{}\n", encoding="utf-8")
    _project(tmp_path, ["python"], ["pip"])
    assert mod.run(tmp_path) == 1
    assert any("npm" in e for e in mod.ERRORS)
