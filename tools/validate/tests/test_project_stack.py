"""Tests de tools/validate/project_stack.py."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from typing import Any

import pytest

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


def test_every_marker_is_detected(tmp_path: Path) -> None:
    mod = load()
    for name in ("a.rs", "a.py", "a.md", "a.tsx", "a.go", "A.java", "target/b.kt"):
        (tmp_path / name).parent.mkdir(exist_ok=True)
        (tmp_path / name).write_text("", encoding="utf-8")
    for name in (
        "package.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "requirements.txt",
        "Cargo.toml",
        "go.mod",
        "composer.json",
        "Gemfile",
    ):
        (tmp_path / name).write_text("", encoding="utf-8")
    languages = ["rust", "python", "markdown", "typescript", "go", "java"]
    managers = ["npm", "pnpm", "yarn", "pip", "cargo", "go", "composer", "bundler"]
    _project(tmp_path, languages, managers)
    assert mod.run(tmp_path) == 0
    _project(tmp_path, [*languages, "cobol"], [*managers[1:], "apt"])
    assert mod.run(tmp_path) == 1
    assert mod.ERRORS == [
        "lenguaje declarado sin artefactos en el repo: cobol",
        "gestor de paquetes detectado sin declarar en stack.package_managers: npm",
        "gestor declarado sin manifiesto en el repo: apt",
    ]


def test_unusable_project_file_says_why(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    mod = load()
    assert mod.run(tmp_path) == 1
    assert "FAIL falta .machineroom/project.yaml" in capsys.readouterr().out
    path = tmp_path / ".machineroom" / "project.yaml"
    path.parent.mkdir()
    for content, expected in (("a: [", "YAML inválido"), ("- a", "falta el bloque stack"), ("", "falta el bloque")):
        path.write_text(content, encoding="utf-8")
        assert mod.run(tmp_path) == 1
        out = capsys.readouterr().out
        assert expected in out
        assert "PROJECT-STACK: CON-FALLOS" in out


def test_the_canon_reads_its_own_project_file(tmp_path: Path) -> None:
    mod = load()
    for marker in mod._CANON_MARKERS:
        (tmp_path / marker).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / marker).write_text("", encoding="utf-8")
    assert mod.project_file(tmp_path) == tmp_path / "config" / "project.yaml"
    assert mod.main() == 0
