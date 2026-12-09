"""Tests de tools/validate/adr_index.py."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from typing import Any

ADR = Path(__file__).resolve().parents[1] / "adr_index.py"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("adr_index_test", ADR)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _adr(root: Path, name: str) -> None:
    path = root / "docs" / "architecture" / "decisions" / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("# ADR\n", encoding="utf-8")


def _readme(root: Path, rows: list[str]) -> None:
    path = root / "docs" / "architecture" / "decisions" / "README.md"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("# ADRs\n\n| ID | Título |\n|----|--------|\n" + "\n".join(rows) + "\n", encoding="utf-8")


def test_contiguous_sequence_passes(tmp_path: Path) -> None:
    mod = load()
    _adr(tmp_path, "ADR-0001-one.md")
    _adr(tmp_path, "ADR-0002-two.md")
    _readme(tmp_path, ["| [ADR-0001](./ADR-0001-one.md) | one |", "| [ADR-0002](./ADR-0002-two.md) | two |"])
    assert mod.run(tmp_path) == 0


def test_reserved_gap_documented_passes(tmp_path: Path) -> None:
    mod = load()
    _adr(tmp_path, "ADR-0001-one.md")
    _adr(tmp_path, "ADR-0003-three.md")
    _readme(
        tmp_path,
        [
            "| [ADR-0001](./ADR-0001-one.md) | one |",
            "| ADR-0002 | reservado |",
            "| [ADR-0003](./ADR-0003-three.md) | three |",
        ],
    )
    assert mod.run(tmp_path) == 0


def test_undocumented_gap_fails(tmp_path: Path) -> None:
    mod = load()
    _adr(tmp_path, "ADR-0001-one.md")
    _adr(tmp_path, "ADR-0003-three.md")
    _readme(tmp_path, ["| [ADR-0001](./ADR-0001-one.md) | one |", "| [ADR-0003](./ADR-0003-three.md) | three |"])
    assert mod.run(tmp_path) == 1
    assert any("hueco" in e for e in mod.ERRORS)


def test_unlinked_file_fails(tmp_path: Path) -> None:
    mod = load()
    _adr(tmp_path, "ADR-0001-one.md")
    _readme(tmp_path, [])
    assert mod.run(tmp_path) == 1
    assert any("no enlazado" in e for e in mod.ERRORS)


def test_duplicate_number_fails(tmp_path: Path) -> None:
    mod = load()
    _adr(tmp_path, "ADR-0001-one.md")
    _adr(tmp_path, "ADR-0001-other.md")
    _readme(tmp_path, ["| [ADR-0001](./ADR-0001-one.md) | one |"])
    assert mod.run(tmp_path) == 1
    assert any("duplicado" in e for e in mod.ERRORS)
