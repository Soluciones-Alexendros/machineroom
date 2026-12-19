"""Generated execution-contract rules stay byte-identical to the neutral source."""

from __future__ import annotations

import importlib.util
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[3]
RENDER = ROOT / "tools" / "contracts" / "render_execution_contract.py"


def load() -> Any:
    spec = importlib.util.spec_from_file_location("render_execution_contract_test", RENDER)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _copy_contract_tree(destination: Path) -> None:
    for relative in (
        "docs/contracts/execution-contract.md",
        ".cursor/rules/machineroom.mdc",
        ".claude/rules/machineroom.md",
        ".grok/rules/machineroom.md",
    ):
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / relative, target)


def test_repository_generated_rules_match_the_source() -> None:
    module = load()
    assert module.generate(ROOT, check=True) == []


def test_cursor_rule_body_matches_the_committed_contract() -> None:
    module = load()
    source = (ROOT / "docs/contracts/execution-contract.md").read_text(encoding="utf-8")
    rendered = module.render_cursor(source)
    committed = (ROOT / ".cursor/rules/machineroom.mdc").read_text(encoding="utf-8")
    assert rendered == committed
    assert source in committed
    assert "alwaysApply: true" in committed
    assert not source.startswith("---\n")


def test_source_change_without_regen_fails_check(tmp_path: Path) -> None:
    _copy_contract_tree(tmp_path)
    source = tmp_path / "docs/contracts/execution-contract.md"
    source.write_text(source.read_text(encoding="utf-8") + "\n<!-- drift -->\n", encoding="utf-8")
    module = load()
    changed = module.generate(tmp_path, check=True)
    assert changed
    proc = subprocess.run(
        [sys.executable, str(RENDER), "--check", "--root", str(tmp_path)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 1
    assert "stale" in proc.stderr


def test_regen_twice_is_idempotent(tmp_path: Path) -> None:
    _copy_contract_tree(tmp_path)
    module = load()
    source = tmp_path / "docs/contracts/execution-contract.md"
    source.write_text(source.read_text(encoding="utf-8") + "\n<!-- regen -->\n", encoding="utf-8")
    first = module.generate(tmp_path, check=False)
    second = module.generate(tmp_path, check=False)
    assert first
    assert second == []
    assert module.generate(tmp_path, check=True) == []
