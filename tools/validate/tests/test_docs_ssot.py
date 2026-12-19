"""Tests de tools/validate/docs_ssot.py (una fuente por concepto)."""

from __future__ import annotations

import importlib.util
import shutil
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[3]
DOCS_SSOT = Path(__file__).resolve().parents[1] / "docs_ssot.py"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("docs_ssot_test", DOCS_SSOT)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


def _copy_repo_docs(destination: Path) -> Any:
    mod = load()
    for rel in mod.INSTRUCTION_FILES:
        target = destination / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / rel, target)
    return mod


def test_repository_has_one_source_per_concept() -> None:
    mod = load()
    assert mod.run(ROOT) == 0, "\n".join(mod.ERRORS)


def test_restated_contract_fails(tmp_path: Path) -> None:
    mod = _copy_repo_docs(tmp_path)
    agents = tmp_path / "AGENTS.md"
    agents.write_text(agents.read_text(encoding="utf-8") + "\nMutation goes through run_registered.\n")
    assert mod.run(tmp_path) == 1
    assert any("execution-contract" in error and "AGENTS.md" in error for error in mod.ERRORS)


def test_missing_table_row_fails(tmp_path: Path) -> None:
    mod = _copy_repo_docs(tmp_path)
    standard = tmp_path / "docs" / "STANDARD.md"
    text = standard.read_text(encoding="utf-8")
    standard.write_text(
        text.replace("| lifecycle          | `AGENTS.md`                            |\n", ""),
        encoding="utf-8",
    )
    assert mod.run(tmp_path) == 1
    assert any("falta el concepto 'lifecycle'" in error for error in mod.ERRORS)


def test_unregistered_table_row_fails(tmp_path: Path) -> None:
    mod = _copy_repo_docs(tmp_path)
    standard = tmp_path / "docs" / "STANDARD.md"
    text = standard.read_text(encoding="utf-8")
    marker = "| fleet-contract     | `templates/product/AGENTS.md`          |"
    standard.write_text(
        text.replace(marker, marker + "\n| invented           | `AGENTS.md`                            |"),
        encoding="utf-8",
    )
    assert mod.run(tmp_path) == 1
    assert any("no registrado" in error for error in mod.ERRORS)


def test_owner_losing_the_concept_fails(tmp_path: Path) -> None:
    mod = _copy_repo_docs(tmp_path)
    glossary = tmp_path / "docs" / "GLOSARIO.md"
    text = glossary.read_text(encoding="utf-8")
    glossary.write_text(text.replace("**español**", "el idioma acordado"), encoding="utf-8")
    assert mod.run(tmp_path) == 1
    assert any("language" in error and "GLOSARIO.md ya no enuncia" in error for error in mod.ERRORS)


def test_missing_owner_file_fails(tmp_path: Path) -> None:
    mod = _copy_repo_docs(tmp_path)
    (tmp_path / "docs" / "install.md").unlink()
    assert mod.run(tmp_path) == 1
    assert any("falta la fuente docs/install.md" in error for error in mod.ERRORS)


def test_generated_rule_may_restate_the_contract(tmp_path: Path) -> None:
    """Derived surface files copy the owner; that is not a second SSOT."""
    mod = _copy_repo_docs(tmp_path)
    derived = tmp_path / ".cursor" / "rules" / "machineroom.mdc"
    derived.parent.mkdir(parents=True, exist_ok=True)
    derived.write_text("run_registered is required.\n", encoding="utf-8")
    assert ".cursor/rules/machineroom.mdc" in mod.DERIVED_FILES
    assert mod.run(tmp_path) == 0, "\n".join(mod.ERRORS)
